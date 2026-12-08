public class Main {
    interface A {
        static A of() {
            return null;
        }

        default String a() {
            return "a";
        }
    }

    interface B {
        static B of(String s) {
            return null;
        }

        static int of() {
            return 0;
        }

        default String b() {
            return "b";
        }
    }

    static class C implements A, B {}

    static <T extends A & B> String use(T t) {
        return t.a() + t.b();
    }

    public static void main(String[] args) {
        System.out.println(use(new C()));
    }
}
