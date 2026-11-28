public class Main {
    enum Color { RED, GREEN, BLUE }
    sealed interface I permits Color2, Other {}
    enum Color2 implements I { CYAN, MAGENTA }
    record Other(int v) implements I {}

    static String color(Color c) {
        return switch (c) {
            case null -> "null";
            case RED -> "red";
            case Color x when x == Color.GREEN -> "green";
            case Color x -> "other " + x;
        };
    }

    static String sealed(I i) {
        return switch (i) {
            case Color2.CYAN -> "cyan";
            case Color2.MAGENTA -> "magenta";
            case Other(int v) when v > 3 -> "big";
            case Other o -> "other";
        };
    }

    static String string(String s) {
        return switch (s) {
            case "a" -> "A";
            case "b" -> "B";
            case null, default -> "dflt";
        };
    }

    static String boxed(Integer i) {
        return switch (i) {
            case null -> "null";
            case 1 -> "one";
            case Integer j when j > 100 -> "big";
            case Integer j -> "int " + j;
        };
    }

    static String guardBinding(Object o) {
        return switch (o) {
            case Object x when x instanceof String s && s.length() > 1 -> "long " + s;
            case String s -> "short " + s;
            default -> "?";
        };
    }

    static int nested(Object o) {
        int result = 0;
        switch (o) {
            case Integer i when i > 0:
                result = switch (i) {
                    case 1 -> 10;
                    default -> {
                        if (i > 5) {
                            yield 50;
                        }
                        yield i;
                    }
                };
                break;
            case Integer i:
                result = -1;
                break;
            case CharSequence cs:
                result = cs.length();
                break;
            default:
                result = 99;
        }
        return result;
    }

    public static void main(String[] args) {
        for (Color c : new Color[] {null, Color.RED, Color.GREEN, Color.BLUE}) {
            System.out.println(color(c));
        }
        System.out.println(sealed(Color2.CYAN) + sealed(Color2.MAGENTA) + sealed(new Other(5)) + sealed(new Other(1)));
        System.out.println(string(null) + string("a") + string("b") + string("c"));
        System.out.println(boxed(null) + boxed(1) + boxed(200) + boxed(7));
        System.out.println(guardBinding("xy") + guardBinding("x") + guardBinding(1));
        System.out.println(nested(1) + " " + nested(9) + " " + nested(3) + " " + nested(-1) + " " + nested("abc") + " " + nested(2.0));
    }
}
