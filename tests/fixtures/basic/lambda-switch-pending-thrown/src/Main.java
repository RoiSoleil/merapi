import java.io.IOException;

public class Main {
    interface CheckedSupplier<O, T extends Throwable> {
        O get() throws T;
    }

    static <R, T extends Throwable> R attempt(CheckedSupplier<R, T> s) throws T {
        return s.get();
    }

    @SuppressWarnings("unchecked")
    static <T> T load() throws IOException {
        return (T) "loaded";
    }

    static String switched(int k) throws IOException {
        return attempt(() -> switch (k) {
            case 1 -> load();
            default -> "x";
        });
    }

    static String caught(int k) {
        return attempt(() -> {
            try {
                return switch (k) {
                    case 1 -> load();
                    default -> "y";
                };
            } catch (IOException e) {
                return "caught";
            }
        });
    }

    public static void main(String[] args) throws IOException {
        System.out.println(switched(1) + " " + switched(2));
        System.out.println(caught(1) + " " + caught(2));
    }
}
