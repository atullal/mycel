PREFIX ?= $(HOME)/.local
ROOT := ../..
NATIVE_LIBRARY ?= $(ROOT)/target/release/libmycel_native.so
APP_ID := com.atullal.mycel.nativeapp
HICOLOR := $(DESTDIR)$(PREFIX)/share/icons/hicolor
INTER_DIR := $(ROOT)/design/fonts/inter
CATALOGS := $(wildcard locale/*/LC_MESSAGES/mycel.mo)
# Shown in Settings as "Version {x}". Packaging sets MYCEL_NATIVE_VERSION; otherwise the workspace version.
VERSION ?= $(or $(MYCEL_NATIVE_VERSION),$(shell sed -n 's/^version = "\(.*\)"/\1/p' $(ROOT)/Cargo.toml | head -n 1))
all:
	cd $(ROOT) && cargo build --locked -p mycel-native --release
install: all install-files
install-files:
	install -Dm755 mycel-gtk $(DESTDIR)$(PREFIX)/bin/mycel-gtk
	install -Dm755 $(NATIVE_LIBRARY) $(DESTDIR)$(PREFIX)/lib/mycel/libmycel_native.so
	install -Dm644 mycel_media.py $(DESTDIR)$(PREFIX)/lib/mycel/mycel_media.py
	install -Dm644 mycel_tokens.py $(DESTDIR)$(PREFIX)/lib/mycel/mycel_tokens.py
	install -Dm644 mycel-tokens.css $(DESTDIR)$(PREFIX)/lib/mycel/mycel-tokens.css
	install -Dm644 mycel-tokens-dark.css $(DESTDIR)$(PREFIX)/lib/mycel/mycel-tokens-dark.css
	install -Dm644 mycel-tokens-vars.css $(DESTDIR)$(PREFIX)/lib/mycel/mycel-tokens-vars.css

# The integrated GTK client loads these files together.
ifneq ($(wildcard mycel_desktop.py),)
	install -Dm644 -t $(DESTDIR)$(PREFIX)/lib/mycel mycel_desktop.py mycel_photo.py mycel-tokens-hc.css mycel-tokens-hc-dark.css
	install -Dm644 -t $(DESTDIR)$(PREFIX)/lib/mycel/fonts $(INTER_DIR)/InterVariable.ttf $(INTER_DIR)/OFL.txt
endif
	for catalog in $(CATALOGS); do install -Dm644 "$$catalog" "$(DESTDIR)$(PREFIX)/share/$$catalog" || exit 1; done
	install -Dm644 $(ROOT)/design/brand/wordmark-black.svg $(DESTDIR)$(PREFIX)/lib/mycel/mycel-wordmark-black.svg
	install -Dm644 $(ROOT)/design/brand/wordmark-white.svg $(DESTDIR)$(PREFIX)/lib/mycel/mycel-wordmark-white.svg
	install -Dm644 mycel-mark.png $(DESTDIR)$(PREFIX)/lib/mycel/mycel-mark.png
	for size in 48 96 192; do \
		install -Dm644 $(ROOT)/design/brand/mark-3d/loader/mark-loader-$$size-sprite.webp $(DESTDIR)$(PREFIX)/lib/mycel/mark-3d/mark-loader-$$size-sprite.webp; \
		install -Dm644 $(ROOT)/design/brand/mark-3d/loader/mark-loader-$$size-sprite.json $(DESTDIR)$(PREFIX)/lib/mycel/mark-3d/mark-loader-$$size-sprite.json; \
	done
	printf '%s\n' '$(VERSION)' > $(DESTDIR)$(PREFIX)/lib/mycel/version
	install -d $(DESTDIR)$(PREFIX)/share/dbus-1/services
	sed 's|@PREFIX@|$(PREFIX)|g' com.atullal.mycel.nativeapp.service.in > $(DESTDIR)$(PREFIX)/share/dbus-1/services/com.atullal.mycel.nativeapp.service
	install -Dm644 com.atullal.mycel.nativeapp.desktop $(DESTDIR)$(PREFIX)/share/applications/com.atullal.mycel.nativeapp.desktop
	install -Dm644 com.atullal.mycel.nativeapp.metainfo.xml $(DESTDIR)$(PREFIX)/share/metainfo/com.atullal.mycel.nativeapp.metainfo.xml
	for size in 16 32 64 128 256 512 1024; do \
		install -Dm644 ../apple/Assets.xcassets/AppIcon.appiconset/mac-$$size.png \
			"$(HICOLOR)/$${size}x$${size}/apps/$(APP_ID).png" || exit 1; \
	done
	install -Dm644 $(APP_ID)-symbolic.svg $(HICOLOR)/symbolic/apps/$(APP_ID)-symbolic.svg
.PHONY: all install install-files
.NOTPARALLEL: install
