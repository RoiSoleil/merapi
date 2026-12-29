import java.util.Collection;
import java.util.List;

class X {
    <T> String pick(List<? extends T> values) { return ""; }
    <T> void pick(Collection<T> values) {}

    String test() {
        return pick(null);
    }
}
