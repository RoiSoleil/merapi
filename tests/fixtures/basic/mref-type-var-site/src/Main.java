import java.util.List;
import java.util.Optional;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    interface Settable<T extends Settable<T>> {
        T withHeader(String h);
    }

    record Command(String header) implements Settable<Command> {
        public Command withHeader(String h) {
            return new Command(h);
        }
    }

    abstract static class Setter<C extends Settable<? extends C>> {
        Optional<String> defaults(boolean present) {
            return present ? Optional.of("default") : Optional.empty();
        }

        C apply(C command, boolean present) {
            return defaults(present).<C>map(command::withHeader).orElse(command);
        }
    }

    static <L extends List<? extends CharSequence>> Function<Integer, ? extends CharSequence> getter(L list) {
        return list::get;
    }

    static <S extends Supplier<? extends Number>> Number supply(S s) {
        Supplier<Number> n = s::get;
        return n.get();
    }

    public static void main(String[] args) {
        Setter<Command> setter = new Setter<>() {};
        System.out.println(setter.apply(new Command("none"), true));
        System.out.println(setter.apply(new Command("none"), false));
        System.out.println(getter(List.of("a", "b")).apply(1));
        System.out.println(supply(() -> 42));
    }
}
