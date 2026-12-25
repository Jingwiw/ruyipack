// SPDX-FileCopyrightText: (C) 2026 Institute of Software, Chinese Academy of Sciences (ISCAS)
// SPDX-FileCopyrightText: (C) 2026 openRuyi Project Contributors
// SPDX-FileContributor: Zephyr Du <zhonghang.or@isrc.iscas.ac.cn>
//
// SPDX-License-Identifier: MulanPSL-2.0

//! One-step ecosystem import: `TakoPack` discovers an online crate or `PyPI`
//! package, `RuyiPack` turns the canonical facts into authoring TOML.

use super::{NewError, Options, show_authoring};
use crate::{file_output, workspace};
use semver::Version;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    io::{self, Write},
};
use takopack_core::{
    Dependency, DependencyKind, DependencySource, Ecosystem, Feature, Output, Package,
};

#[derive(Clone, Copy)]
enum Source {
    Cargo,
    PyPI,
}

fn run(
    options: &Options,
    workspace: &workspace::Workspace,
    input: &str,
    source: Source,
) -> Result<(), NewError> {
    let (name, version) = split_input(input, source.label())?;
    let (output, package) = match source {
        Source::Cargo => fetch_cargo(name, version)?,
        Source::PyPI => fetch_pypi(name, version)?,
    };
    let (contents, package_name) = authoring(workspace, &output, &package, source.label())?;
    if let Some(explicit) = options.pkgname.as_deref()
        && explicit != package_name
    {
        return Err(NewError::Input(format!(
            "package.name {package_name:?} conflicts with --pkgname {explicit:?}"
        )));
    }
    let preview = options.stdout || options.diff;
    let mut development = workspace
        .new_development(
            &options.name,
            Some(&package_name),
            preview,
            workspace::DevelopmentKind::Local,
        )
        .map_err(NewError::Workspace)?;
    let manifest = development.manifest();
    if !preview {
        development.create().map_err(NewError::Workspace)?;
    }
    if preview {
        let text = if options.diff {
            file_output::target_diff(&manifest, &contents).map_err(NewError::Output)?
        } else {
            contents
        };
        io::stdout()
            .lock()
            .write_all(text.as_bytes())
            .map_err(|error| NewError::Output(file_output::OutputError::Stdout(error)))?;
    } else {
        let outcome = options
            .output
            .publish(&manifest, &contents)
            .map_err(NewError::Output)?;
        if matches!(outcome, file_output::EditOutcome::Written(ref path) if path != &manifest) {
            return Err(NewError::Input(
                "copy is not bound to this WORK; authoring input is unchanged".into(),
            ));
        }
    }
    if !preview {
        show_authoring(&options.name, &manifest)?;
    }
    Ok(())
}

impl Source {
    fn label(self) -> &'static str {
        match self {
            Self::Cargo => "crate",
            Self::PyPI => "pypi",
        }
    }
}

pub(super) fn from_cargo(
    options: &Options,
    workspace: &workspace::Workspace,
    input: &str,
) -> Result<(), NewError> {
    run(options, workspace, input, Source::Cargo)
}

pub(super) fn from_pypi(
    options: &Options,
    workspace: &workspace::Workspace,
    input: &str,
) -> Result<(), NewError> {
    run(options, workspace, input, Source::PyPI)
}

fn split_input<'a>(input: &'a str, kind: &str) -> Result<(&'a str, Option<&'a str>), NewError> {
    let (name, version) = match input.split_once('@') {
        Some((name, version)) => (name, Some(version)),
        None => (input, None),
    };
    if name.is_empty() || version.is_some_and(str::is_empty) || name.contains('@') {
        return Err(NewError::Input(format!(
            "{kind}: expected NAME or NAME@VERSION, got {input:?}"
        )));
    }
    Ok((name, version))
}

fn fetch_cargo(name: &str, version: Option<&str>) -> Result<(Output, Package), NewError> {
    use takopack_rust::cargo::{Process, source::crates_io::FromCratesIoBuilder};

    let mut builder = FromCratesIoBuilder::new(name.to_owned());
    if let Some(version) = version {
        builder.version(version.to_owned());
    }
    let source = builder
        .resolve()
        .map_err(|error| NewError::Input(format!("crate {name}: {error}")))?;
    let directory =
        tempfile::tempdir().map_err(|error| NewError::Input(format!("crate {name}: {error}")))?;
    let mut process = Process::from(source, directory.path());
    let output = process
        .load()
        .map_err(|error| NewError::Input(format!("crate {name}: {error}")))?
        .clone();
    let package = select_package(&output, name)?;
    Ok((output, package))
}

fn select_package(output: &Output, name: &str) -> Result<Package, NewError> {
    if output.packages.len() == 1 {
        return Ok(output.packages[0].clone());
    }
    output
        .packages
        .iter()
        .find(|package| {
            package.base.identity.name == name
                || package.base.identity.name.eq_ignore_ascii_case(name)
        })
        .cloned()
        .ok_or_else(|| {
            NewError::Input(format!(
                "crate {name}: the archive contains {} packages and none matches the requested name",
                output.packages.len()
            ))
        })
}

fn fetch_pypi(name: &str, version: Option<&str>) -> Result<(Output, Package), NewError> {
    let fetched = takopack_python::pypi::PypiFetcher::new(name, version)
        .fetch()
        .map_err(|error| NewError::Input(format!("pypi {name}: {error:?}")))?;
    let output = fetched
        .output()
        .map_err(|error| NewError::Input(format!("pypi {name}: {error}")))?;
    let package = output.packages.first().cloned().ok_or_else(|| {
        NewError::Input(format!(
            "pypi {name}: the sdist contains no package metadata"
        ))
    })?;
    Ok((output, package))
}

fn authoring(
    workspace: &workspace::Workspace,
    output: &Output,
    package: &Package,
    kind: &str,
) -> Result<(String, String), NewError> {
    let author = workspace
        .author()
        .map_err(NewError::Workspace)?
        .ok_or_else(|| {
            NewError::Input(
                "author is missing or invalid; set author = \"Name <email>\" in .ruyiconfig/config.toml"
                    .into(),
            )
        })?;
    let year = time::OffsetDateTime::now_local()
        .map(|now| now.year())
        .unwrap_or_else(|_| time::OffsetDateTime::now_utc().year())
        .to_string();

    let (
        package_name,
        version,
        globals,
        source_url,
        requires,
        provides,
        statements,
        files,
        system,
        build_requires,
        stages,
        subpackages,
    ) = match kind {
        "crate" => cargo_parts(output, package)?,
        _ => python_parts(output, package)?,
    };

    let mut root = toml::Table::new();
    let mut spec = toml::Table::new();
    spec.insert("copyright-years".into(), toml::Value::String(year));
    spec.insert(
        "contributors".into(),
        toml::Value::Array(vec![toml::Value::String(author.to_owned())]),
    );
    if !globals.is_empty() {
        let mut table = toml::Table::new();
        for (name, value) in globals {
            table.insert(name, toml::Value::String(value));
        }
        spec.insert("globals".into(), toml::Value::Table(table));
    }
    root.insert("spec".into(), toml::Value::Table(spec));

    let summary = summary(package, kind);
    let license = license(package, &package_name)?;
    let homepage = homepage(package, kind);
    let description = if kind == "crate" {
        format!(
            "Source code for takopackized Rust crate \"{}\"",
            package.base.identity.name
        )
    } else {
        description(package, &summary)
    };
    let vcs = package
        .base
        .description
        .vcs
        .as_deref()
        .and_then(normalize_https);

    let mut pkg = toml::Table::new();
    pkg.insert("name".into(), toml::Value::String(package_name.clone()));
    pkg.insert("version".into(), toml::Value::String(version));
    pkg.insert("summary".into(), toml::Value::String(summary));
    pkg.insert("license".into(), toml::Value::String(license));
    pkg.insert("url".into(), toml::Value::String(homepage));
    pkg.insert("description".into(), toml::Value::String(description));
    if let Some(vcs) = vcs {
        let mut table = toml::Table::new();
        table.insert("git".into(), toml::Value::String(vcs));
        pkg.insert("vcs".into(), toml::Value::Table(table));
    }
    if !requires.is_empty() {
        pkg.insert("requires".into(), strings(requires));
    }
    if !provides.is_empty() {
        pkg.insert("provides".into(), strings(provides));
    }
    if !statements.is_empty() {
        pkg.insert("statements".into(), strings(statements));
    }
    pkg.insert("noarch".into(), toml::Value::Boolean(true));
    let mut files_table = toml::Table::new();
    if !files.0.is_empty() {
        files_table.insert("entries".into(), strings(files.0));
    }
    if !files.1.is_empty() {
        files_table.insert("lists".into(), strings(files.1));
    }
    pkg.insert("files".into(), toml::Value::Table(files_table));
    root.insert("package".into(), toml::Value::Table(pkg));

    let mut source_table = toml::Table::new();
    source_table.insert("url".into(), toml::Value::String(source_url));
    if let Some(checksum) = output.source.checksum.as_deref() {
        source_table.insert("sha256".into(), toml::Value::String(checksum.to_owned()));
    }
    let mut sources = toml::Table::new();
    sources.insert("0".into(), toml::Value::Table(source_table));
    root.insert("sources".into(), toml::Value::Table(sources));

    let mut build = toml::Table::new();
    build.insert("system".into(), toml::Value::String(system));
    if !stages.is_empty() {
        build.insert("stages".into(), toml::Value::Table(stages));
    }
    root.insert("build".into(), toml::Value::Table(build));

    if !build_requires.is_empty() {
        let mut table = toml::Table::new();
        table.insert("rpm".into(), strings(build_requires));
        root.insert("build-requires".into(), toml::Value::Table(table));
    }
    if !subpackages.is_empty() {
        root.insert("subpackages".into(), toml::Value::Table(subpackages));
    }

    let contents = toml::to_string_pretty(&toml::Value::Table(root))
        .map_err(|error| NewError::Input(format!("cannot serialize authoring TOML: {error}")))?;
    let contents = format!(
        "# SPDX-FileCopyrightText: (C) 2026 Institute of Software, Chinese Academy of Sciences (ISCAS)\n\
         # SPDX-FileCopyrightText: (C) 2026 openRuyi Project Contributors\n\
         # SPDX-FileContributor: {author}\n\
         #\n\
         # SPDX-License-Identifier: MulanPSL-2.0\n\n\
         {contents}"
    );
    Ok((contents, package_name))
}

type Parts = (
    String,
    String,
    BTreeMap<String, String>,
    String,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    (Vec<String>, Vec<String>),
    String,
    Vec<String>,
    toml::Table,
    toml::Table,
);

fn cargo_parts(output: &Output, package: &Package) -> Result<Parts, NewError> {
    let name = package.base.identity.name.as_str();
    let version = package
        .base
        .identity
        .version
        .as_semver()
        .ok_or_else(|| NewError::Input(format!("crate {name}: version is not SemVer")))?;
    let normalized = normalize_name(name);
    let compat = calculate_compat_version(version);
    let pkgname = format!("{normalized}-{compat}");
    let rpm_name = format!("rust-{pkgname}");
    let full_version = version.to_string();
    let rpm_version = rpm_version(version);
    let mut globals = BTreeMap::new();
    globals.insert("crate_name".into(), name.to_owned());
    globals.insert("full_version".into(), full_version);
    globals.insert("pkgname".into(), pkgname);

    let mut source_url = output
        .source
        .url
        .clone()
        .ok_or_else(|| NewError::Input(format!("crate {name}: source URL is missing")))?;
    // RPM's %setup recognizes archive suffixes; crates.io serves .crate.
    // The fragment is RPM naming metadata and is not part of the HTTP request.
    if !source_url.contains('#') {
        write!(source_url, "#/{rpm_name}-{rpm_version}.tar.gz")
            .expect("writing to a String cannot fail");
    }
    let mut requires = Vec::new();
    for dependency in &package.base.dependencies {
        requires.extend(requirement_lines(dependency).map_err(NewError::Input)?);
    }
    let provides = vec!["crate(%{pkgname}) = %{version}".to_owned()];
    let files = (
        vec!["%{_datadir}/cargo/registry/%{crate_name}-%{version}/".to_owned()],
        Vec::new(),
    );

    let mut subpackages = toml::Table::new();
    let feature_summary = package_summary(package);
    for feature in merge_features(&package.base.features) {
        let target = feature.name;
        let normalized_target = normalize_feature_name(target);
        let mut aliases: Vec<&str> = feature
            .provides
            .iter()
            .skip(1)
            .map(String::as_str)
            .collect();
        aliases.sort_by_key(|alias| normalize_feature_name(alias));
        aliases.dedup();
        let mut summary = format!("{feature_summary} - feature \"{target}\"");
        if !aliases.is_empty() {
            write!(summary, " and {} more", aliases.len())
                .expect("writing to a String cannot fail");
        }
        let mut requires = vec!["crate(%{pkgname}) = %{version}".to_owned()];
        for required in &feature.requires {
            let required = normalize_feature_name(required);
            requires.push(format!("crate(%{{pkgname}}/{required}) = %{{version}}"));
        }
        for dependency in feature.dependencies {
            requires.extend(requirement_lines(dependency).map_err(NewError::Input)?);
        }
        let provides: BTreeSet<String> = feature
            .provides
            .iter()
            .map(|feature| normalize_feature_name(feature))
            .collect();
        let provides = provides
            .into_iter()
            .map(|provide| format!("crate(%{{pkgname}}/{provide}) = %{{version}}"))
            .collect::<Vec<_>>();
        let mut description = format!(
            "This metapackage enables feature \"{target}\" for the Rust {name} crate, by pulling in any additional dependencies needed by that feature."
        );
        if !aliases.is_empty() {
            write!(
                description,
                "\n\nAdditionally, this package also provides {}.",
                alias_sentence(&aliases)
            )
            .expect("writing to a String cannot fail");
        }
        let mut table = toml::Table::new();
        table.insert("full-name".into(), toml::Value::Boolean(true));
        table.insert("summary".into(), toml::Value::String(summary));
        table.insert("description".into(), toml::Value::String(description));
        table.insert("requires".into(), strings(requires));
        table.insert("provides".into(), strings(provides));
        subpackages.insert(
            format!("{rpm_name}+{normalized_target}"),
            toml::Value::Table(table),
        );
    }

    Ok((
        rpm_name,
        rpm_version,
        globals,
        source_url,
        requires,
        provides,
        Vec::new(),
        files,
        "rustcrates".to_owned(),
        vec!["rust-rpm-macros".to_owned()],
        toml::Table::new(),
        subpackages,
    ))
}

fn python_parts(output: &Output, package: &Package) -> Result<Parts, NewError> {
    let srcname = package.base.identity.name.clone();
    let pypi_name = match &package.ecosystem {
        Ecosystem::Python(python) => python.pypi_name.clone().unwrap_or_else(|| srcname.clone()),
        _ => srcname.clone(),
    };
    let name = format!("python-{srcname}");
    let mut globals = BTreeMap::new();
    globals.insert("srcname".into(), srcname.clone());
    let needs_pypi_name = pypi_name.to_lowercase() != srcname;
    if needs_pypi_name {
        globals.insert("pypi_name".into(), pypi_name);
    }
    let source_url = output
        .source
        .url
        .clone()
        .ok_or_else(|| NewError::Input(format!("pypi {srcname}: source URL is missing")))?;
    let provides = vec!["python3-%{srcname} = %{version}-%{release}".to_owned()];
    let statements = vec!["%python_provide python3-%{srcname}".to_owned()];
    let module = if needs_pypi_name {
        "%{pypi_name}"
    } else {
        "%{srcname}"
    };
    let mut stages = toml::Table::new();
    let mut install = toml::Table::new();
    install.insert(
        "options".into(),
        toml::Value::Array(vec![toml::Value::String(format!("-l {module}"))]),
    );
    stages.insert("install".into(), toml::Value::Table(install));
    let mut generate = toml::Table::new();
    generate.insert(
        "replace".into(),
        toml::Value::String("%pyproject_buildrequires".to_owned()),
    );
    stages.insert(
        "generate_buildrequires".into(),
        toml::Value::Table(generate),
    );

    Ok((
        name,
        output_package_version(package),
        globals,
        source_url,
        Vec::new(),
        provides,
        statements,
        (Vec::new(), vec!["%{pyproject_files}".to_owned()]),
        "pyproject".to_owned(),
        vec![
            "pyproject-rpm-macros".to_owned(),
            "pkgconfig(python3)".to_owned(),
        ],
        stages,
        toml::Table::new(),
    ))
}

fn output_package_version(package: &Package) -> String {
    package.base.identity.version.to_string()
}

fn summary(package: &Package, kind: &str) -> String {
    if kind == "crate" {
        return format!("Rust crate \"{}\"", package.base.identity.name);
    }
    let fallback = format!("Python package \"{}\"", package.base.identity.name);
    let value = package
        .base
        .description
        .summary
        .as_deref()
        .unwrap_or_default();
    let value = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>();
    let value = value.trim().trim_end_matches('.').trim();
    if value.is_empty() {
        fallback
    } else {
        value.to_owned()
    }
}

fn license(package: &Package, package_name: &str) -> Result<String, NewError> {
    package
        .base
        .description
        .license
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            NewError::Input(format!(
                "{package_name}: upstream license is missing; fill package.license before gen"
            ))
        })
}

fn homepage(package: &Package, kind: &str) -> String {
    let fallback = if kind == "crate" {
        format!("https://crates.io/crates/{}", package.base.identity.name)
    } else {
        format!("https://pypi.org/project/{}/", package.base.identity.name)
    };
    package
        .base
        .description
        .url
        .as_deref()
        .and_then(normalize_https)
        .unwrap_or(fallback)
}

fn normalize_https(value: &str) -> Option<String> {
    let value = value.trim();
    let value = value
        .strip_prefix("git+")
        .or_else(|| value.strip_prefix("git:"))
        .unwrap_or(value);
    if value.chars().any(char::is_whitespace) {
        return None;
    }
    let url = url::Url::parse(value).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    Some(value.to_owned())
}

fn description(package: &Package, fallback: &str) -> String {
    let Some(value) = package.base.description.description.as_deref() else {
        return fallback.to_owned();
    };
    let mut lines = Vec::new();
    for line in value.replace("\r\n", "\n").split('\n') {
        let line = line
            .chars()
            .map(|c| {
                if c == '\t' || (!c.is_control()) {
                    c
                } else {
                    ' '
                }
            })
            .collect::<String>();
        if line.trim_start().starts_with('%') {
            continue;
        }
        lines.push(line);
    }
    let value = lines.join("\n");
    let value = value.trim();
    if value.is_empty() {
        fallback.to_owned()
    } else {
        value.to_owned()
    }
}

fn strings(values: impl IntoIterator<Item = String>) -> toml::Value {
    toml::Value::Array(values.into_iter().map(toml::Value::String).collect())
}

fn normalize_name(name: &str) -> String {
    name.replace('_', "-").to_lowercase()
}

fn normalize_feature_name(feature: &str) -> String {
    feature
        .replace('_', "-")
        .to_lowercase()
        .trim_start_matches('-')
        .to_owned()
}

fn calculate_compat_version(version: &Version) -> String {
    if !version.pre.is_empty() {
        format!(
            "{}.{}.{}-{}",
            version.major, version.minor, version.patch, version.pre
        )
    } else if version.major > 0 {
        version.major.to_string()
    } else if version.minor > 0 {
        format!("0.{}", version.minor)
    } else {
        format!("0.0.{}", version.patch)
    }
}

fn rpm_version(version: &Version) -> String {
    let mut result = format!("{}.{}.{}", version.major, version.minor, version.patch);
    if !version.pre.is_empty() {
        result.push('-');
        result.push_str(version.pre.as_str());
    }
    result
}

struct FeatureSpec<'a> {
    name: &'a str,
    requires: Vec<&'a str>,
    dependencies: &'a [Dependency],
    provides: Vec<String>,
    removed: bool,
}

fn merge_features(features: &[Feature]) -> Vec<FeatureSpec<'_>> {
    let mut specs: Vec<FeatureSpec<'_>> = features
        .iter()
        .map(|feature| FeatureSpec {
            name: &feature.name,
            requires: feature
                .features
                .iter()
                .filter(|name| !name.is_empty() && name.as_str() != feature.name)
                .map(String::as_str)
                .collect(),
            dependencies: &feature.dependencies,
            provides: vec![feature.name.clone()],
            removed: false,
        })
        .collect();
    for index in 0..specs.len() {
        if specs[index].removed || specs[index].requires.len() != 1 {
            continue;
        }
        let target_name = specs[index].requires[0];
        let Some(target) = specs
            .iter()
            .position(|spec| !spec.removed && spec.name == target_name)
        else {
            continue;
        };
        if specs[index].dependencies == specs[target].dependencies {
            let alias = specs[index].name.to_owned();
            specs[target].provides.push(alias);
            specs[index].removed = true;
        }
    }
    for left in 0..specs.len() {
        if specs[left].removed {
            continue;
        }
        for right in (left + 1)..specs.len() {
            if specs[right].removed {
                continue;
            }
            if specs[left].requires == specs[right].requires
                && specs[left].dependencies == specs[right].dependencies
            {
                let alias = specs[right].name.to_owned();
                specs[left].provides.push(alias);
                specs[right].removed = true;
            }
        }
    }
    specs.retain(|spec| !spec.removed);
    specs
}

fn package_summary(package: &Package) -> String {
    let Some(description) = package.base.description.description.as_deref().or(package
        .base
        .description
        .summary
        .as_deref())
    else {
        return format!("Rust crate \"{}\"", package.base.identity.name);
    };
    let mut text = description
        .replace("\n\n", "\r")
        .replace('\n', " ")
        .replace('\r', "\n")
        .trim()
        .to_owned();
    for article in ["a ", "an ", "the "] {
        if text
            .get(..article.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(article))
        {
            text = text[article.len()..].to_owned();
            break;
        }
    }
    let end = text.find('\n').into_iter().chain(text.find(". ")).min();
    if let Some(end) = end {
        text.truncate(end);
    }
    let summary = text.trim_end_matches('.').trim();
    if summary.is_empty() {
        return format!("Rust crate \"{}\"", package.base.identity.name);
    }
    let mut chars = summary.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => format!("Rust crate \"{}\"", package.base.identity.name),
    }
}

fn alias_sentence(aliases: &[&str]) -> String {
    match aliases {
        [] => unreachable!("alias_sentence is only called with aliases"),
        [alias] => format!("the \"{alias}\" feature"),
        [rest @ .., last] => format!("the \"{}\", and \"{}\" features", rest.join("\", \""), last),
    }
}

fn requirement_lines(dependency: &Dependency) -> Result<Vec<String>, String> {
    match &dependency.source {
        DependencySource::CratesIo => {}
        other => {
            return Err(format!(
                "dependency {:?} uses unsupported source {other:?}; vendor it before importing",
                dependency.package_name
            ));
        }
    }
    let version = dependency
        .lower_bound
        .as_ref()
        .map(|version| format!(" >= {version}"))
        .unwrap_or_default();
    Ok(dependency_capabilities(dependency)
        .into_iter()
        .map(|capability| format!("crate({capability}){version}"))
        .collect())
}

fn dependency_capabilities(dependency: &Dependency) -> Vec<String> {
    let base = capability_name(dependency);
    dependency_features(dependency)
        .into_iter()
        .map(|feature| match feature {
            Some(feature) => format!("{base}/{feature}"),
            None => base.clone(),
        })
        .collect()
}

fn capability_name(dependency: &Dependency) -> String {
    let base = normalize_name(&dependency.package_name);
    match dependency.lower_bound.as_ref() {
        Some(version) => format!("{base}-{}", capability_suffix(version)),
        None => base,
    }
}

fn capability_suffix(version: &Version) -> String {
    if version.pre.is_empty() {
        calculate_compat_version(version)
    } else {
        format!(
            "{}.{}.{}-{}",
            version.major, version.minor, version.patch, version.pre
        )
    }
}

fn dependency_features(dependency: &Dependency) -> Vec<Option<String>> {
    let mut features = Vec::new();
    if dependency.kind == DependencyKind::Build {
        features.push(None);
    } else if dependency.default_features {
        features.push(Some("default".to_owned()));
    }
    features.extend(
        dependency
            .features
            .iter()
            .map(|feature| Some(normalize_feature_name(feature))),
    );
    if features.is_empty() {
        features.push(None);
    }
    features.sort();
    features.dedup();
    features
}
