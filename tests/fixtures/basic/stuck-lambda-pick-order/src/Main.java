import java.util.ArrayList;
import java.util.Collections;
import java.util.Iterator;
import java.util.List;
import java.util.function.BiFunction;
import java.util.function.Function;

public class Main {
    static <A, C> C zip(Function<? super A, ? extends C> f, A a) {
        return f.apply(a);
    }

    static <A, B> A unf(Function<? super B, A> f, B b) {
        return f.apply(b);
    }

    static <A> Iterable<A> snoc(A a, Iterable<A> as) {
        List<A> out = new ArrayList<>();
        as.forEach(out::add);
        out.add(a);
        return out;
    }

    static <A, B, C> Iterable<C> zipWith(
            BiFunction<? super A, ? super B, ? extends C> f, Iterable<A> as, Iterable<B> bs) {
        List<C> out = new ArrayList<>();
        Iterator<A> i = as.iterator();
        Iterator<B> j = bs.iterator();
        while (i.hasNext() && j.hasNext()) {
            out.add(f.apply(i.next(), j.next()));
        }
        return out;
    }

    static <A, B> Iterable<A> unfoldr(Function<? super B, List<A>> f, B b) {
        return f.apply(b);
    }

    static <A> String first(A as) {
        A r = zip(a -> a, unf(k -> as, 0));
        return String.valueOf(r);
    }

    static <A> Iterable<Iterable<A>> tails(List<A> as) {
        return snoc(Collections.emptyList(),
                zipWith((a, __) -> a, unfoldr(k -> Collections.nCopies(as.size(), as.subList(k, as.size())), 0), as));
    }

    public static void main(String[] args) {
        System.out.println(first("x"));
        System.out.println(tails(List.of(1, 2, 3)));
    }
}
