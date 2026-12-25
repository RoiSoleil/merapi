import java.util.Collection;
import java.util.List;

public class Main<T> {
    Main(Class<T> c) {}

    static Object anonymous = new Main(String.class) {};

    static class Raw extends Main {
        Raw() {
            super(String.class);
        }
    }

    static class Base {
        Base(Collection<String> c) {}
    }

    static class Derived extends Base {
        Derived(Collection c) {
            super(c);
        }
    }
}
