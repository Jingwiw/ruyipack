# SPDX-FileCopyrightText: (C) 2026 Institute of Software, Chinese Academy of Sciences (ISCAS)
# SPDX-FileCopyrightText: (C) 2026 openRuyi Project Contributors
# SPDX-FileContributor: Zephyr Du <zhonghang.or@isrc.iscas.ac.cn>
#
# SPDX-License-Identifier: MulanPSL-2.0

%global srcname requests

Name:           python-requests
Version:        2.32.3
Release:        %autorelease
Summary:        Python HTTP for Humans
License:        Apache-2.0
URL:            https://github.com/psf/requests
#!RemoteAsset:  sha256:55365417734eb18255590a9ff9eb97e9e1da868d4ccd6402399eaf68af20a760
Source0:        https://files.pythonhosted.org/packages/63/70/2bf7780ad2d390a8d301ad0b550f1581eadbd9a20f896afe06353c2a2913/requests-2.32.3.tar.gz
BuildArch:      noarch
BuildSystem:    pyproject

BuildOption(install):  -l %{srcname}

BuildRequires:  pyproject-rpm-macros
BuildRequires:  pkgconfig(python3)

Provides:       python3-%{srcname} = %{version}-%{release}

%python_provide python3-%{srcname}

%description
Requests** is a simple, yet elegant, HTTP library.

%generate_buildrequires
%pyproject_buildrequires

%files -f %{pyproject_files}

%changelog
%autochangelog
