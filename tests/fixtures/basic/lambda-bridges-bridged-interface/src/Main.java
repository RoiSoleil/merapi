import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.function.Supplier;

public class Main {
    interface H {
        Object m();
    }

    interface N extends H {
        String m();
    }

    interface S extends Supplier<Object> {
        String get();
    }

    static void show(Object o) {
        String[] names = Arrays.stream(o.getClass().getDeclaredMethods())
                .map(m -> m.getReturnType().getSimpleName() + " " + m.getName())
                .sorted()
                .toArray(String[]::new);
        System.out.println(Arrays.toString(names));
    }

    static String moo() {
        return "moo";
    }

    public static void main(String[] args) {
        N lambda = () -> "hi";
        N ref = Main::moo;
        S s = () -> "s";
        show(lambda);
        show(ref);
        show(s);
        System.out.println(((H) lambda).m() + " " + ((H) ref).m() + " " + ((Supplier<?>) s).get());
    }
}
