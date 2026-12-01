import java.util.function.Supplier;

public class Main {
    static void eq(long a, long b) { System.out.println("long " + a); }
    static void eq(Object a, Object b) { System.out.println("Object " + a); }

    static void take(int x) { System.out.println("int " + x); }
    static void take(Integer x) { System.out.println("Integer " + x); }

    static String unescape(String s) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            sb.append(switch (c) {
                case 'n' -> '\n';
                case 't' -> '\t';
                case 'q' -> c == 'q' ? '"' : '\'';
                default -> c;
            });
        }
        return sb.toString();
    }

    public static void main(String[] args) {
        System.out.println(unescape("antbq").length());
        int x = args.length;
        System.out.println(switch (x) {
            case 1 -> x = 1;
            case 2 -> {
                yield x = 2;
            }
            default -> x = 3;
        });
        String shape = "mixed";
        eq(switch (shape) {
            case "allNull" -> 2;
            case "mixed" -> 3;
            default -> 0;
        }, 3);
        Integer boxed = 5;
        take(switch (x) {
            case 1 -> boxed;
            default -> Integer.valueOf(6);
        });
        take(switch (x) {
            case 1 -> 7;
            default -> boxed.intValue();
        });
        int y = x;
        Supplier<Object> s = () -> switch (y) {
            case 9 -> 'a';
            default -> 8;
        };
        System.out.println(s.get());
    }
}
