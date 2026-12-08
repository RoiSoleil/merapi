import java.util.Arrays;

public class Main {
    abstract static class Base<T> {
        abstract Object make(T t);
    }

    static class Stream<T> extends Base<T> {
        String make(T t) {
            return "stream " + t;
        }

        static class Pushed<T> extends Middle<T> {
        }

        static class Direct<T> extends Stream<T> {
        }

        static class ViaLater<T> extends Later<T> {
        }
    }

    static void show(Class<?> c) {
        String[] names = Arrays.stream(c.getDeclaredMethods())
                .map(m -> m.getReturnType().getSimpleName() + " " + m.getName() + (m.isBridge() ? " bridge" : ""))
                .sorted()
                .toArray(String[]::new);
        System.out.println(c.getSimpleName() + " " + Arrays.toString(names));
    }

    public static void main(String[] args) {
        show(Stream.class);
        show(Stream.Pushed.class);
        show(Stream.Direct.class);
        show(Stream.ViaLater.class);
        show(Middle.class);
        show(Later.class);
        show(Last.class);
        Base<String> b = new Stream.Pushed<>();
        System.out.println(b.make("x"));
    }
}

class Later<T> extends Main.Stream<T> {
}

class Last<T> extends Later<T> {
}
