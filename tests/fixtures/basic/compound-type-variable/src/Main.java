import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Supplier;

public class Main {
    static class Box<T> {
        T value;
        static Object shared;

        Box(T value) {
            this.value = value;
        }

        T get() {
            return value;
        }
    }

    static class Bounded<N extends Number> {
        N number;
        N[] numbers;
    }

    static class Holder<T> {
        static <S> Holder<S> of(S s) {
            Holder<S> h = new Holder<>();
            h.item = s;
            return h;
        }

        T item;
    }

    static <T> T id(T t) {
        return t;
    }

    static <E> E first(List<E> list) {
        return list.get(0);
    }

    public static void main(String[] args) {
        Map<String, int[]> counts = new HashMap<>();
        counts.computeIfAbsent("k", k -> new int[1])[0]++;
        counts.computeIfAbsent("k", k -> new int[1])[0] += 2;
        ++counts.get("k")[0];
        counts.get("k")[0] <<= 1;
        System.out.println(counts.get("k")[0]);

        Box<Integer> box = new Box<>(1);
        box.value++;
        ++box.value;
        box.value += 10;
        box.value *= 2;
        int seen = box.value--;
        System.out.println(box.value + " " + seen + " " + (box.value++ + ++box.value));

        Box<String> text = new Box<>("a");
        text.value += "b";
        text.value += 1;
        text.value += text.get();
        System.out.println(text.value);

        Box<Long> wide = new Box<>(5L);
        wide.value += 3;
        wide.value <<= 2;
        long w = wide.value++;
        System.out.println(wide.value + " " + w);

        Box<Double> real = new Box<>(1.5);
        real.value /= 2;
        real.value--;
        System.out.println(real.value);

        Box<Character> ch = new Box<>('a');
        ch.value++;
        ch.value++;
        System.out.println(ch.value);

        Bounded<Integer> bounded = new Bounded<>();
        bounded.number = 4;
        bounded.number++;
        bounded.number -= 1;
        bounded.numbers = new Integer[] {7, 8};
        bounded.numbers[1]++;
        bounded.numbers[0] *= 3;
        System.out.println(bounded.number + " " + bounded.numbers[0] + " " + bounded.numbers[1]);

        Box<int[]> arrays = new Box<>(new int[] {1, 2});
        arrays.value[1] += 40;
        arrays.get()[0]--;
        id(arrays.value)[0] += 100;
        System.out.println(arrays.value[0] + " " + arrays.value[1]);

        List<long[]> longs = new ArrayList<>();
        longs.add(new long[] {9});
        first(longs)[0] *= 3;
        longs.get(0)[0]++;
        System.out.println(longs.get(0)[0]);

        Holder<Integer> holder = Holder.of(3);
        Holder.of(holder).item.item++;
        holder.item += holder.item;
        System.out.println(holder.item);

        Supplier<Box<Integer>> supplier = () -> box;
        supplier.get().value += 1000;
        System.out.println(box.value);

        Box<Integer>[] boxes = new Box[] {new Box<>(1)};
        boxes[0].value++;
        boxes[0].value += boxes[0].value;
        System.out.println(boxes[0].value);

        Box<String> nothing = new Box<>(null);
        nothing.value += null;
        System.out.println(nothing.value);
    }
}
