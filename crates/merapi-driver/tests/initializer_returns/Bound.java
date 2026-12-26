package initializer_returns;

import java.util.function.Predicate;

abstract class Base { Base() { } void s(int i) { } }
class Bound {
    Object a = new Base() {
        { s(1);
            s(2);
        }
        Predicate<Object> p(Class<?> c) {
            return String.class::isInstance;
        }
    };
    Object b = new Base() {
        { s(1); }
        Predicate<Object> p(Class<?> c) {
            return c::isInstance;
        }
    };
    Object c = new Base() {
        int q = 1;
        Predicate<Object> p(Class<?> c) {
            return x -> true;
        }
    };
    Object d = new Base() {
        { s(1); }
        Predicate<Object> p(Class<?> c) {
            return x -> true;
        }
    };
    Object e = new Base() {
        Predicate<Object> p(Class<?> c) {
            return String.class::isInstance;
        }
    };
    Object f = new Base() {
        { s(1); }
        Object p(Class<?> c) {
            return String.class;
        }
    };
    static class G extends Base {
        { s(1); }
        Predicate<Object> p(Class<?> c) {
            return String.class::isInstance;
        }
    }
}
