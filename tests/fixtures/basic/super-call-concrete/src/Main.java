import java.util.AbstractMap;
import java.util.Collections;
import java.util.Map;
import java.util.Set;
public class Main {
    interface Get<K, V> { Set<Map.Entry<K, V>> entrySet(); }
    interface IterableMap<K, V> extends Map<K, V>, Get<K, V> { }
    interface BidiMap<K, V> extends IterableMap<K, V> { }
    interface OrderedMap<K, V> extends IterableMap<K, V> { }
    interface OrderedBidiMap<K, V> extends BidiMap<K, V>, OrderedMap<K, V> { }
    static abstract class AbstractIterableMap<K, V> extends AbstractMap<K, V> implements IterableMap<K, V> { }
    static class Decorator<K, V> extends AbstractIterableMap<K, V> {
        @Override public Set<Map.Entry<K, V>> entrySet() { return Collections.singletonMap((K) null, (V) null).entrySet(); }
    }
    static class Bidi<K, V> extends Decorator<K, V> implements BidiMap<K, V> { }
    static class Ordered<K, V> extends Bidi<K, V> implements OrderedBidiMap<K, V> { }
    static class Leaf<K, V> extends Ordered<K, V> {
        @Override public Set<Map.Entry<K, V>> entrySet() { return super.entrySet(); }
    }
    public static void main(String[] args) {
        System.out.println(new Leaf<String, String>().entrySet().size());
        System.out.println(new Leaf<String, Integer>().size());
    }
}
