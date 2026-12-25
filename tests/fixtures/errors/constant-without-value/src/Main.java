import java.io.Closeable;

interface Constants {
    int FIRST = 1;
    int SECOND;
    String THIRD = "", FOURTH;
}

class Main {
    void m() throws Exception {
        try (Closeable c) {
        }
        try (Closeable d == null) {
        }
    }
}
