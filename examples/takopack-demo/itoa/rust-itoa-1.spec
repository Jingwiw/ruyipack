# SPDX-FileCopyrightText: (C) 2026 Institute of Software, Chinese Academy of Sciences (ISCAS)
# SPDX-FileCopyrightText: (C) 2026 openRuyi Project Contributors
# SPDX-FileContributor: Zephyr Du <zhonghang.or@isrc.iscas.ac.cn>
#
# SPDX-License-Identifier: MulanPSL-2.0

%global crate_name itoa
%global full_version 1.0.17
%global pkgname itoa-1

Name:           rust-itoa-1
Version:        1.0.17
Release:        %autorelease
Summary:        Rust crate "itoa"
License:        MIT OR Apache-2.0
URL:            https://github.com/dtolnay/itoa
VCS:            git:https://github.com/dtolnay/itoa
#!RemoteAsset:  sha256:92ecc6618181def0457392ccd0ee51198e065e016d1d527a7ac1b6dc7c1f09d2
Source0:        https://static.crates.io/crates/itoa/itoa-1.0.17.crate#/rust-itoa-1-1.0.17.tar.gz
BuildArch:      noarch
BuildSystem:    rustcrates

BuildRequires:  rust-rpm-macros

Provides:       crate(%{pkgname}) = %{version}

%description
Source code for takopackized Rust crate "itoa"

%package        -n rust-itoa-1+default
Summary:        Fast integer primitive to string conversion - feature "default"

Requires:       crate(%{pkgname}) = %{version}

Provides:       crate(%{pkgname}/default) = %{version}

%description    -n rust-itoa-1+default
This metapackage enables feature "default" for the Rust itoa crate, by pulling in any additional dependencies needed by that feature.

%package        -n rust-itoa-1+no-panic
Summary:        Fast integer primitive to string conversion - feature "no-panic"

Requires:       crate(%{pkgname}) = %{version}
Requires:       crate(no-panic-0.1/default) >= 0.1.0

Provides:       crate(%{pkgname}/no-panic) = %{version}

%description    -n rust-itoa-1+no-panic
This metapackage enables feature "no-panic" for the Rust itoa crate, by pulling in any additional dependencies needed by that feature.

%files
%{_datadir}/cargo/registry/%{crate_name}-%{version}/

%files -n rust-itoa-1+default

%files -n rust-itoa-1+no-panic

%changelog
%autochangelog
