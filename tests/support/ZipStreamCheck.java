// Reads a ZIP from stdin front to back with java.util.zip.ZipInputStream,
// the way many Android apps do (no central directory, no seeking).
// Used by tests/zip_test.rs:  java tests/support/ZipStreamCheck.java < file.zip
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

public class ZipStreamCheck {
    public static void main(String[] args) throws Exception {
        int entries = 0;
        try (ZipInputStream zip = new ZipInputStream(System.in)) {
            byte[] buffer = new byte[65536];
            ZipEntry entry;
            while ((entry = zip.getNextEntry()) != null) {
                while (zip.read(buffer) > 0) { } // reading to the end also checks the CRC
                entries++;
            }
        }
        System.out.println("entries=" + entries);
    }
}
