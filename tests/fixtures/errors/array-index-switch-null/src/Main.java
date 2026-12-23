public class Main {
    static int index(int[] values, int n, Integer boxed) {
        return values[switch (n) {
            case 0 -> null;
            default -> boxed;
        }];
    }

    static int[] dimension(int n, Integer boxed) {
        return new int[switch (n) {
            case 0 -> boxed;
            default -> null;
        }];
    }

    static int tooWide(int[] values, int n) {
        return values[switch (n) {
            case 0 -> 1;
            default -> 2L;
        }];
    }
}
