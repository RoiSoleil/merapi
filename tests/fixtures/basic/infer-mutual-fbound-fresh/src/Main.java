import java.util.function.Consumer;
import java.util.function.Function;

public class Main {
    interface SectionBuilder<B extends SectionBuilder<B, C>, C extends Section<C, B>> {}

    interface Section<C extends Section<C, B>, B extends SectionBuilder<B, C>> {}

    interface WithSection<C extends Section<C, B>, B extends SectionBuilder<B, C>> {
        Class<C> sectionClass();
    }

    interface Supplier<T> {}

    static class Resilience implements Section<Resilience, Resilience.Builder> {
        static class Builder implements SectionBuilder<Builder, Resilience> {
            long duration;

            Builder duration(long d) {
                duration = d;
                return this;
            }
        }
    }

    static class ResilienceSupplier implements Supplier<String>, WithSection<Resilience, Resilience.Builder> {
        public Class<Resilience> sectionClass() {
            return Resilience.class;
        }
    }

    static class CacheBuilder {
        <B extends SectionBuilder<B, C>, C extends Section<C, B>, S extends WithSection<C, B> & Supplier<?>>
                CacheBuilder setupWith(Function<CacheBuilder, S> setup, Consumer<B> section) {
            System.out.println(setup.apply(this).sectionClass().getSimpleName());
            return this;
        }
    }

    static ResilienceSupplier enable(CacheBuilder b) {
        return new ResilienceSupplier();
    }

    static <B extends SectionBuilder<B, C>, C extends Section<C, B>> String visit(Consumer<B> c) {
        return "visited";
    }

    public static void main(String[] args) {
        new CacheBuilder().setupWith(Main::enable, b -> b.duration(4711));
        new CacheBuilder().setupWith(b -> enable(b), b -> {
            b.duration(1);
        });
        System.out.println(visit(b -> {}));
    }
}
