import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.function.*;
import java.util.stream.*;

@FunctionalInterface
interface Op<T> {
    T apply(T a, T b);
    default Op<T> twice() { return (a, b) -> apply(apply(a, b), b); }
    static <T> Op<T> first() { return (a, b) -> a; }
}

interface Shape { double area(); }

public class Main extends Base implements Serializable {
    static int counter;
    final transient List<Runnable> tasks = new ArrayList<>();
    static Supplier<String> st;

    static {
        int k = 7;
        st = () -> "static init " + k;
    }

    {
        tasks.add(() -> counter++);
    }

    Main() {
        String who = "ctor";
        tasks.add(() -> System.out.println(who + " " + name()));
    }

    String name() { return "Main"; }

    @Override
    String hello() { return "sub"; }

    void supers() {
        Supplier<String> s = super::hello;
        Supplier<String> t = () -> super.hello() + "/" + this.hello();
        System.out.println(s.get() + " " + t.get());
    }

    static String fmt(String f, Object... args) { return String.format(f, args); }

    static <T extends Comparable<T>> T max(T a, T b) { return a.compareTo(b) >= 0 ? a : b; }

    public static void main(String[] args) throws Exception {
        Main m = new Main();
        m.tasks.forEach(Runnable::run);
        System.out.println(counter);
        System.out.println(st.get());
        m.supers();
        Op<Integer> add = (a, b) -> a + b;
        System.out.println(add.twice().apply(1, 2));
        System.out.println(Op.<String>first().apply("x", "y"));
        BiFunction<String, Object, String> f1 = Main::fmt;
        System.out.println(f1.apply("<%s>", 5));
        Function<String, String> f0 = Main::fmt;
        System.out.println(f0.apply("plain"));
        BinaryOperator<String> mx = Main::max;
        System.out.println(mx.apply("pear", "apple"));
        Function<? super String, ? extends Number> len = s -> s.length();
        System.out.println(len.apply("four"));
        System.out.println(Stream.of("a", "bb", "ccc").map((String s) -> s.length()).collect(Collectors.toList()));
        ExecutorService ex = Executors.newSingleThreadExecutor();
        Future<String> fut = ex.submit(() -> "callable");
        Future<?> fut2 = ex.submit(() -> System.out.println("runnable"));
        fut2.get();
        System.out.println(fut.get());
        ex.shutdown();
        Runnable ser = (Runnable & Serializable) () -> System.out.println("ser " + counter);
        ser.run();
        Supplier<Integer> sz = (Supplier<Integer> & Serializable) m::size;
        Object o = roundTrip(ser);
        ((Runnable) o).run();
        @SuppressWarnings("unchecked")
        Supplier<Integer> sz2 = (Supplier<Integer>) roundTrip(sz);
        System.out.println(sz2.get());
        boolean flag = args.length == 0;
        Supplier<String> cond = flag ? () -> "yes" : () -> "no";
        System.out.println(cond.get());
        Shape sq = () -> 4.0;
        System.out.println(sq.area());
        Callable<Void> cv = () -> { System.out.println("void callable"); return null; };
        cv.call();
        IntBinaryOperator ib = Math::max;
        System.out.println(ib.applyAsInt(3, 9));
        ToIntFunction<String> ti = String::length;
        System.out.println(ti.applyAsInt("abcde"));
        Function<String[], List<String>> asl = Arrays::asList;
        System.out.println(asl.apply(new String[] {"p", "q"}));
        Object[] objs = Stream.of(1, 2).toArray(Integer[]::new);
        System.out.println(objs.length + " " + objs.getClass().getSimpleName());
        UnaryOperator<String> uo = String::trim;
        System.out.println("[" + uo.apply("  t  ") + "]");
        Thread t = new Thread(() -> System.out.println("thread"));
        t.start();
        t.join();
        Optional.of("opt").ifPresent(System.out::println);
        System.out.println(Stream.iterate(1, x -> x * 2).limit(5).map(String::valueOf).collect(Collectors.joining(",")));
    }

    int size() { return 3; }

    static Object roundTrip(Object o) throws Exception {
        ByteArrayOutputStream bos = new ByteArrayOutputStream();
        try (ObjectOutputStream oos = new ObjectOutputStream(bos)) {
            oos.writeObject(o);
        }
        try (ObjectInputStream ois = new ObjectInputStream(new ByteArrayInputStream(bos.toByteArray()))) {
            return ois.readObject();
        }
    }
}

class Base {
    String hello() { return "base"; }
}
