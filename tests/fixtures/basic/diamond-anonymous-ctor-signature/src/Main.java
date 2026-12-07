import java.util.function.Function;

public class Main {
    static Function<String, String> diamond(String p) {
        return new Function<>() {
            public String apply(String s) {
                return p + s;
            }
        };
    }

    static Function<String, String> explicit(String p) {
        return new Function<String, String>() {
            public String apply(String s) {
                return p + s;
            }
        };
    }

    static Object cls(String p) {
        return new Object() {
            public String toString() {
                return p;
            }
        };
    }

    public static void main(String[] args) throws Exception {
        System.out.println(diamond("a").apply("b") + explicit("c").apply("d") + cls("e"));
        for (String n : new String[] {"Main$1", "Main$2", "Main$3"}) {
            System.out.println(java.util.Arrays.toString(Class.forName(n).getDeclaredConstructors()[0].getGenericParameterTypes()));
        }
    }
}
