import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Optional;
import java.util.function.Function;

public class Main {
    interface Publisher<T> {
        List<T> items();
    }

    static class Flux<T> implements Publisher<T> {
        final List<T> items;

        Flux(List<T> items) {
            this.items = items;
        }

        public List<T> items() {
            return items;
        }

        static <T> Flux<T> from(Publisher<? extends T> source) {
            return new Flux<>(new ArrayList<T>(source.items()));
        }

        <V> Flux<V> concatMap(Function<? super T, ? extends Publisher<? extends V>> mapper) {
            List<V> out = new ArrayList<>();
            for (T t : items) {
                out.addAll(mapper.apply(t).items());
            }
            return new Flux<>(out);
        }

        <R> Flux<R> map(Function<? super T, ? extends R> mapper) {
            List<R> out = new ArrayList<>();
            for (T t : items) {
                out.add(mapper.apply(t));
            }
            return new Flux<>(out);
        }
    }

    interface Statement<S> {}

    record Simple(String text) implements Statement<Simple> {}

    static String write(Publisher<? extends CharSequence> body) {
        return String.join(",", body.items());
    }

    static String flatten(Publisher<? extends Publisher<? extends CharSequence>> publisher) {
        return write(Flux.from(publisher).concatMap(Flux::from));
    }

    static final List<Flux<? extends Iterable<? extends Statement<?>>>> batches = new ArrayList<>();

    static void add(Flux<? extends Statement<?>> statement) {
        batches.add(statement.map(List::of));
    }

    interface Principal {}

    record Authentication(List<String> roles) implements Principal {}

    static class Resolver {
        Collection<? extends CharSequence> authorities(Principal principal) {
            return Optional.of(principal)
                    .filter(this::supported)
                    .map(this.principalClass()::cast)
                    .map(this::authorities)
                    .orElseThrow(IllegalStateException::new);
        }

        <T> Collection<? extends CharSequence> authorities(Authentication a) {
            return a.roles();
        }

        Boolean supported(Principal p) {
            return p instanceof Authentication;
        }

        <T> Class<? extends Authentication> principalClass() {
            return Authentication.class;
        }
    }

    public static void main(String[] args) {
        Flux<Flux<String>> nested = new Flux<>(List.of(new Flux<>(List.of("a", "b")), new Flux<>(List.of("c"))));
        System.out.println(flatten(nested));
        add(new Flux<>(List.of(new Simple("x"), new Simple("y"))));
        System.out.println(batches.get(0).items());
        System.out.println(new Resolver().authorities(new Authentication(List.of("admin", "user"))));
    }
}
