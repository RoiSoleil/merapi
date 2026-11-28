import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;

class Box<T> {
    final T value;

    <S extends T> Box(S value) {
        this.value = value;
    }

    static <T> Box<T> of(T t) {
        return new Box<>(t);
    }

    <R> Box<R> map(Box<R> other) {
        return other;
    }
}

public class Main {
    static <T> List<T> listOf(T a, T b) {
        List<T> out = new ArrayList<>();
        out.add(a);
        out.add(b);
        return out;
    }

    static <T extends Comparable<? super T>> T largest(Collection<? extends T> c) {
        return Collections.max(c);
    }

    static <E> Set<E> union(Set<? extends E> a, Set<? extends E> b) {
        Set<E> out = new HashSet<>(a);
        out.addAll(b);
        return out;
    }

    static String describe(List<? extends Number> nums) {
        return nums.size() + ":" + nums.get(0).intValue();
    }

    static <T> T[] same(T[] arr) {
        return arr;
    }

    @SafeVarargs
    static <T> int count(T... items) {
        return items.length;
    }

    public static void main(String[] args) {
        List<List<Integer>> grid = listOf(Arrays.asList(1, 2), Collections.singletonList(3));
        System.out.println(grid);
        System.out.println(largest(Arrays.asList("b", "z", "a")));
        System.out.println(largest(listOf(4, 2)));
        Set<Number> u = union(new HashSet<>(Arrays.asList(1, 2)), new HashSet<>(Arrays.asList(2.5)));
        System.out.println(u.size());
        System.out.println(describe(Arrays.asList(7L, 8L)));
        System.out.println(describe(listOf(1.5, 2.5)));
        Box<Number> bn = new Box<Number>(3);
        System.out.println(bn.value);
        Box<String> bs = Box.of("s");
        System.out.println(bs.map(Box.of(9)).value);
        String[] arr = same(new String[] {"q"});
        System.out.println(arr[0]);
        System.out.println(count(1, "two", 3.0));
        Optional<List<String>> ol = Optional.of(listOf("x", "y"));
        System.out.println(ol.get().get(1));
        Map<String, Integer> m = Collections.singletonMap("k", 5);
        int v = m.get("k");
        System.out.println(v);
        List<? extends Number> wild = listOf(1, 2.0);
        System.out.println(wild.get(1));
        System.out.println(Collections.nCopies(3, "ab"));
        System.out.println(Arrays.asList(new Integer[] {1, 2}).size());
    }
}
