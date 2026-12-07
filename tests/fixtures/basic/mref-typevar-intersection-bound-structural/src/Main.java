import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    enum Size implements Supplier<String> {
        S, M;

        public String get() {
            return name().toLowerCase();
        }
    }

    static <K, T> K apply(T t, Function<T, K> f) {
        return f.apply(t);
    }

    static <K, T extends Enum<T> & Supplier<K>> K key(T t) {
        return apply(t, T::get);
    }

    public static void main(String[] args) {
        System.out.println(key(Size.M));
    }
}
