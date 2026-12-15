package com.atullal.mycel.nativeapp;

import java.io.File;

/** Existing profiles and restored profiles let the native runtime read their own network policy. */
final class FirstConnection {
    private FirstConnection() {}

    static boolean needsChoice(File root) {
        return !new File(root, "mycel.redb").isFile()
                && !new File(root, "active-recovered-profile").isFile();
    }

    static boolean validMode(String mode) {
        return "lan".equals(mode) || "internet".equals(mode);
    }
}
