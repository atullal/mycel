import java.io.OutputStream;
import java.security.MessageDigest;
import java.util.HashSet;
import java.util.HexFormat;
import java.util.jar.JarFile;

/** Verify every bundle payload with JDK 17 before copying it into the release directory. */
public final class VerifyBundle {
    public static void main(String[] args) throws Exception {
        if (args.length != 2) throw new IllegalArgumentException("Expected an AAB and signer SHA-256");
        var expected = HexFormat.of().parseHex(args[1]);
        var sha256 = MessageDigest.getInstance("SHA-256");
        var seen = new HashSet<String>();
        try (var bundle = new JarFile(args[0], true)) {
            var entries = bundle.entries();
            while (entries.hasMoreElements()) {
                var entry = entries.nextElement();
                var name = entry.getName();
                if (entry.isDirectory() || name.matches("(?i)META-INF/(MANIFEST\\.MF|[^/]+\\.(SF|RSA|DSA|EC))")) {
                    continue;
                }
                if (!seen.add(name)) throw new SecurityException("Duplicate bundle entry " + name);
                // JarFile only authenticates a signed entry after reading through the end.
                try (var stream = bundle.getInputStream(entry)) {
                    stream.transferTo(OutputStream.nullOutputStream());
                }
                var signers = entry.getCodeSigners();
                if (signers == null || signers.length != 1) {
                    throw new SecurityException("Expected one signer for " + name);
                }
                var certificate = signers[0].getSignerCertPath().getCertificates().get(0);
                if (!MessageDigest.isEqual(sha256.digest(certificate.getEncoded()), expected)) {
                    throw new SecurityException("Unexpected signing certificate on " + name);
                }
            }
        }
        if (!seen.contains("BundleConfig.pb") || !seen.contains("base/manifest/AndroidManifest.xml")) {
            throw new SecurityException("Expected a bundle configuration and a base manifest");
        }
        System.out.println("Verified " + seen.size() + " signed Android bundle entries");
    }
}
