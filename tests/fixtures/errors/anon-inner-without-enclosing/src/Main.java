public class Main {
    static Object make() {
        return new Outer.Inner<String>() {
        };
    }
}

class Outer {
    class Inner<T> {
        Inner() {
        }
    }
}
