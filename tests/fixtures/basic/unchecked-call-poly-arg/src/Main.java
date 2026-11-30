public class Main {
    static class Params<T> {
        final String name;

        Params(String name) {
            this.name = name;
        }

        public String toString() {
            return name;
        }
    }

    interface Customizer<T> {
        Params<T> customize(Params<T> p);
    }

    static class Stub<T> {
        T value;

        Stub<T> thenReturn(T v) {
            value = v;
            return this;
        }
    }

    static <T> Stub<T> when(T call) {
        return new Stub<>();
    }

    static <T> T id(T t) {
        return t;
    }

    @SuppressWarnings("unchecked")
    static <T> T any(Class<T> type) {
        return (T) new Params<Object>("any");
    }

    @SuppressWarnings("unchecked")
    public static void main(String[] args) {
        Customizer<?> customizer = p -> p;
        Params<?> params = new Params<String>("params");
        System.out.println(when(customizer.customize(any(Params.class))).thenReturn(params).value);
        Params<String> strings = id(customizer.customize(any(Params.class)));
        System.out.println(strings);
    }
}
