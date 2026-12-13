package com.atullal.mycel.nativeapp;

import android.content.ContentResolver;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;

import org.json.JSONObject;

import java.io.*;
import java.nio.file.*;
import java.util.*;

/** Import only the expected legacy data from a user-selected, closed copy of a profile. */
final class LegacyImport {
    private static final Set<String> ROOT_FILES =
            new HashSet<>(
                    Arrays.asList(
                            "mycel.redb",
                            "identity.key",
                            "identity-state.json",
                            "network-mode",
                            "files",
                            "blobs"));
    private static final String ID = DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            NAME = DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            TYPE = DocumentsContract.Document.COLUMN_MIME_TYPE;
    private final ContentResolver resolver;
    private final Uri tree;
    private int entries;

    LegacyImport(Context app, Uri tree) {
        this.resolver = app.getContentResolver();
        this.tree = tree;
    }

    JSONObject restore(File cache) throws Exception {
        File root = Files.createTempDirectory(cache.toPath(), "legacy-").toFile();
        try {
            copyDirectory(DocumentsContract.getTreeDocumentId(tree), root, 0);
            return (JSONObject)
                    Core.run("import_legacy_profile", Core.args("path", root.getPath()));
        } finally {
            erase(root);
        }
    }

    private void copyDirectory(String parent, File into, int depth) throws IOException {
        if (depth > 32) throw new IOException("Profile directory is too deeply nested");
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parent);
        try (Cursor c = resolver.query(children, new String[] {ID, NAME, TYPE}, null, null, null)) {
            if (c == null) throw new IOException("Unable to open the selected folder");
            while (c.moveToNext()) {
                String id = c.getString(0), name = c.getString(1), type = c.getString(2);
                if (name == null
                        || name.isEmpty()
                        || name.equals(".")
                        || name.equals("..")
                        || name.contains("/")
                        || name.contains("\\"))
                    throw new IOException("Invalid file name in profile");
                if (depth == 0
                        && ("identity.tmp".equals(name) || name.startsWith(".identity.key-tmp-")))
                    throw new IOException(
                            "The source has an interrupted identity update. Open and close the"
                                    + " original app, then export a new copy.");
                if (depth == 0 && !ROOT_FILES.contains(name)) continue;
                if (++entries > 100_000)
                    throw new IOException("Too many files in the selected profile");
                File target = new File(into, name);
                if (target.exists()) throw new IOException("Duplicate file in profile");
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(type)) {
                    if (!target.mkdir()) throw new IOException("Cannot stage this folder");
                    copyDirectory(id, target, depth + 1);
                } else
                    try (InputStream in =
                                    resolver.openInputStream(
                                            DocumentsContract.buildDocumentUriUsingTree(tree, id));
                            OutputStream out = new FileOutputStream(target)) {
                        if (in == null) throw new IOException("Couldn’t read a profile file");
                        ChatsActivity.copy(in, out);
                    }
            }
        }
    }

    private static void erase(File f) {
        File[] children = f.listFiles();
        if (children != null) for (File c : children) erase(c);
        f.delete();
    }
}
