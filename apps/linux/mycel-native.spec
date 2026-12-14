# scripts/package-native-rpm.sh stages the same files as the Debian package.
%global debug_package %{nil}
# Reproducible builders supply SOURCE_DATE_EPOCH for the archived commit.
%global source_date_epoch_from_changelog 0
%global __provides_exclude_from ^/usr/lib/mycel/.*$

Name:           mycel-native
Version:        %{mycel_version}
Release:        1%{?dist}
Summary:        Mycel native GTK messenger
License:        (MIT OR Apache-2.0) AND OFL-1.1
URL:            https://mycel-chat.com/

Requires:       python3, python3-gobject, gtk4%{?_isa} >= 4.14
Requires:       gdk-pixbuf2%{?_isa}, librsvg2%{?_isa}
Requires:       /usr/bin/qrencode, /usr/bin/zbarcam, /usr/bin/zbarimg
Requires:       gstreamer1%{?_isa}, gstreamer1-plugins-base%{?_isa}
Requires:       gstreamer1-plugins-good%{?_isa}, gstreamer1-plugins-bad-free%{?_isa}
Requires:       gstreamer1-plugin-openh264%{?_isa}
Recommends:     libsecret%{?_isa}

%description
Encrypted messaging, nearby delivery and native calls.

%install
cp -a "%{_sourcedir}/root/." "%{buildroot}/"

%files
%license %{_licensedir}/%{name}
%{_bindir}/mycel-gtk
%{_prefix}/lib/mycel
%{_datadir}/applications/com.atullal.mycel.nativeapp.desktop
%{_datadir}/dbus-1/services/com.atullal.mycel.nativeapp.service
%{_datadir}/icons/hicolor/*/apps/com.atullal.mycel.nativeapp*
%{_datadir}/locale/*/LC_MESSAGES/mycel.mo
%{_datadir}/metainfo/com.atullal.mycel.nativeapp.metainfo.xml
