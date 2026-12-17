package p;

class LocalAnonCase {
    static class Base {
        static class Nested {
        }
    }

    static class Sub extends Base {
        String run() {
            return "base";
        }
    }

    static String name() {
        Sub sub = new Sub() {
            @Override
            String run() {
                class Local extends Nested {
                }
                Nested nested = new Local();
                return nested.getClass().getSuperclass().getName();
            }
        };
        return sub.run();
    }
}
