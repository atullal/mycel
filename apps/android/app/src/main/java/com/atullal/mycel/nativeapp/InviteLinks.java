package com.atullal.mycel.nativeapp;

import android.net.Uri;

/** The website address invite links use, and the older one the apps still accept. */
final class InviteLinks {
    static final String HOST = "mycel-chat.com";
    static final String PATH = "/invite/";

    private InviteLinks() {}

    static boolean isWebsite(Uri u) {
        if (!"https".equals(u.getScheme()) || u.getPath() == null) return false;
        String host = u.getEncodedAuthority();
        String path = u.getPath();
        if (HOST.equals(host)) return PATH.equals(path) || "/invite".equals(path);
        // Links shared before the site moved to its own domain.
        return "atullal.xyz".equals(host) && ("/mycel/invite/".equals(path) || "/mycel/invite".equals(path));
    }
}
