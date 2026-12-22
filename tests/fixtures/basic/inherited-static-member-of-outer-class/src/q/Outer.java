package q;

public class Outer extends Base {
    static class Nested {
        String read() {
            return field + method();
        }

        void write() {
            field = "written";
            field += "!";
        }
    }

    class Inner {
        String read() {
            return field + method();
        }
    }

    public static void main(String[] args) {
        System.out.println(new Nested().read());
        new Nested().write();
        System.out.println(new Outer().new Inner().read());
        System.out.println(new Object() {
            String read() {
                return field + method();
            }
        }.read());
        System.out.println(new r.Other.Nested().read());
    }
}
