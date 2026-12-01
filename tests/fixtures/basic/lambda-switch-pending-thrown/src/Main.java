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

    static String parenthesized(int k) throws IOException {
        return attempt(() -> switch (k) {
            case 1 -> (load());
            default -> "p";
        });
    }

    static String nestedConditional(int k, boolean b) throws IOException {
        return attempt(() -> switch (k) {
            case 1 -> b ? load() : "w";
            default -> "c";
        });
    }

    static String nestedSwitch(int k) throws IOException {
        return attempt(() -> switch (k) {
            case 1 -> switch (k + 1) {
                case 2 -> load();
                default -> "n";
            };
            default -> "s";
        });
    }

    static String caughtNested(int k, boolean b) {
        return attempt(() -> {
            try {
                return switch (k) {
                    case 1 -> b ? (load()) : "w";
                    default -> switch (k) {
                        case 2 -> load();
                        default -> "z";
                    };
                };
            } catch (IOException e) {
                return "caught";
            }
        });
    }

    static String nestedConditionalReturn(boolean b, boolean c) throws IOException {
        return attempt(() -> b ? (c ? load() : "x") : "y");
    }

    static String nestedConditionalCaught(boolean b, boolean c) {
        return attempt(() -> {
            try {
                return b ? (c ? load() : "x") : "y";
            } catch (IOException e) {
                return "caught";
            }
        });
    }

    public static void main(String[] args) throws IOException {
        System.out.println(nestedConditionalReturn(true, true) + " " + nestedConditionalReturn(false, true));
        System.out.println(nestedConditionalCaught(true, true) + " " + nestedConditionalCaught(true, false));
        System.out.println(switched(1) + " " + switched(2));
        System.out.println(caught(1) + " " + caught(2));
        System.out.println(parenthesized(1) + " " + parenthesized(2));
        System.out.println(nestedConditional(1, true) + " " + nestedConditional(1, false));
        System.out.println(nestedSwitch(1) + " " + nestedSwitch(3));
        System.out.println(caughtNested(1, true) + " " + caughtNested(2, false) + " " + caughtNested(3, false));
    }
}
