public class Main {
    static int n;
    static char c = 'c';
    static Character boxed = 'w';
    static byte b = 3;
    static Byte boxedByte = 4;
    static short s = 6;

    static String show(Object o) {
        return o.getClass().getSimpleName() + " " + o;
    }

    public static void main(String[] args) {
        for (n = 0; n < 3; n++) {
            var chars = switch (n) {
                case 0 -> c;
                case 1 -> c;
                default -> 65;
            };
            var boxedChars = switch (n) {
                case 0 -> boxed;
                case 1 -> 65;
                default -> c;
            };
            var bytes = switch (n) {
                case 0 -> b;
                case 1 -> boxedByte;
                default -> 65;
            };
            var tooWide = switch (n) {
                case 0 -> b;
                case 1 -> b;
                default -> 300;
            };
            var mixed = switch (n) {
                case 0 -> b;
                case 1 -> s;
                default -> 65;
            };
            var constants = switch (n) {
                case 0 -> 65;
                case 1 -> 66;
                default -> c;
            };
            System.out.println(show(chars) + ", " + show(boxedChars) + ", " + show(bytes));
            System.out.println(show(tooWide) + ", " + show(mixed) + ", " + show(constants));
            System.out.println("concatenated " + switch (n) {
                case 0 -> c;
                case 1 -> 65;
                default -> c;
            });
        }
    }
}
