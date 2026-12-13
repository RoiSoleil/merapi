import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.Iterator;
import java.util.PrimitiveIterator;
import java.util.Spliterator;
import java.util.function.Supplier;

interface Base<S extends Base<S>> {
    S parallel();
    S sequential();
    Spliterator<Double> spliterator();
    Iterator<Double> iterator();
    S unordered();
}

abstract class Abs<S extends Base<S>> implements Base<S> {
    public final S parallel() {
        return null;
    }
    public final S sequential() {
        return null;
    }
    @Override
    public Spliterator<Double> spliterator() {
        return null;
    }
    @Override
    public Iterator<Double> iterator() {
        return null;
    }
    @Override
    public S unordered() {
        return null;
    }
    abstract Spliterator<Double> lazySpliterator(Supplier<? extends Spliterator<Double>> supplier);
    abstract Object opWrapSink(int flags, Object sink);
}

interface Sub extends Base<Sub> {
    @Override
    Sub parallel();
    @Override
    Sub sequential();
    @Override
    Spliterator.OfDouble spliterator();
    @Override
    PrimitiveIterator.OfDouble iterator();
}

abstract class Parent<X> extends Abs<Sub> implements Sub {
    @Override
    public final Spliterator.OfDouble spliterator() {
        return null;
    }
    @Override
    public final PrimitiveIterator.OfDouble iterator() {
        return null;
    }
    @Override
    final Spliterator.OfDouble lazySpliterator(Supplier<? extends Spliterator<Double>> supplier) {
        return null;
    }
    @Override
    public Sub unordered() {
        return null;
    }
    Object make(Object mapper) {
        return new Mid<X>() {
            @Override
            Object opWrapSink(int flags, Object sink) {
                return mapper;
            }
        };
    }
    abstract static class Mid<Y> extends Parent<Y> {
    }
}

public class Main {
    static void show(String label, Class<?> c) {
        String[] names = Arrays.stream(c.getDeclaredMethods())
                .map(m -> m.getReturnType().getSimpleName() + " " + m.getName() + (m.isBridge() ? " bridge" : ""))
                .sorted()
                .toArray(String[]::new);
        System.out.println(label + " " + Arrays.toString(names));
    }

    public static void main(String[] args) {
        Parent<Object> parent = new Parent<Object>() {
            @Override
            Object opWrapSink(int flags, Object sink) {
                return sink;
            }
        };
        Object anon = parent.make("mapper");
        show("Parent", Parent.class);
        show("Mid", Parent.Mid.class);
        show("Anon", anon.getClass());
        System.out.println("anon class=" + anon.getClass().getSimpleName());
    }
}
