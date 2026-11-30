import java.util.ArrayList;
import java.util.List;

abstract class Reducer<K, V> {
    public class Context {
        String describe() {
            return "context";
        }
    }

    protected String reduce(K key, Iterable<V> values, Context ctx) {
        return "base";
    }

    String run(K key, V value) {
        List<V> values = new ArrayList<>();
        values.add(value);
        return reduce(key, values, new Context());
    }
}

class WordReducer extends Reducer<String, Integer> {
    @Override
    protected String reduce(String key, Iterable<Integer> values, Context ctx) {
        int sum = 0;
        for (int v : values) {
            sum += v;
        }
        return key + "=" + sum + " " + ctx.describe();
    }
}

abstract class Queue<K, V> {
    protected abstract class Event<T> {
        abstract T value();
    }

    public abstract String put(Event<?> e);

    String offer(T0 t) {
        return put(new Event<String>() {
            String value() {
                return t.name;
            }
        });
    }

    static class T0 {
        final String name;

        T0(String name) {
            this.name = name;
        }
    }
}

class PooledQueue<K, V> extends Queue<K, V> {
    @Override
    public String put(Event<?> e) {
        return "pooled " + e.value();
    }
}

abstract class Outer<T> {
    abstract class Props {
        abstract class Len {
            class Sample {
                String text() {
                    return "sample";
                }
            }

            abstract List<Sample> samples();
        }
    }
}

class Outer2 extends Outer<String> {
    class Props2 extends Props {
        class Len2 extends Len {
            @Override
            List<Sample> samples() {
                return List.of(new Sample());
            }
        }
    }
}

public class Main {
    public static void main(String[] args) {
        System.out.println(new WordReducer().run("k", 3));
        System.out.println(new PooledQueue<String, String>().offer(new Queue.T0("e")));
        Outer2.Props2 props = new Outer2().new Props2();
        Outer2.Props2.Len2 len = props.new Len2();
        System.out.println(len.samples().get(0).text());
    }
}
