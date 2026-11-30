import java.util.Collection;
import java.util.List;
import java.util.function.Supplier;

public class Main {
    interface Provider {
        Object provide();
    }

    public static class Hello implements Provider {
        public Object provide() {
            return "hello";
        }
    }

    static class Picker {
        @SafeVarargs
        final <T> T oneOf(T... array) {
            return array[0];
        }

        <T> T oneOf(Collection<T> collection) {
            return collection.iterator().next();
        }
    }

    static <T> T newInstance(Class<T> klass) {
        try {
            return klass.getDeclaredConstructor().newInstance();
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    static Supplier<?> supplier(Picker picker, List<Class<? extends Provider>> classes) {
        return () -> {
            final Provider provider = newInstance(picker.oneOf(classes));
            return provider.provide();
        };
    }

    public static void main(String[] args) {
        Picker picker = new Picker();
        List<Class<? extends Provider>> classes = List.of(Hello.class);
        System.out.println(supplier(picker, classes).get());
        Provider direct = newInstance(picker.oneOf(classes));
        System.out.println(direct.provide());
    }
}
