package corpus;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.Serializable;
import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Function;
import java.util.function.Supplier;

@Retention(RetentionPolicy.RUNTIME)
@interface Info {
    String value() default "none";
    int[] numbers() default {1, 2, 3};
    ElementType kind() default ElementType.TYPE;
    Class<?> type() default Object.class;
    Retention nested() default @Retention(RetentionPolicy.CLASS);
    long big() default 1L << 40;
    double ratio() default 0.5;
    char letter() default 'x';
    boolean flag() default true;
    byte small() default 7;
    short medium() default 300;
    float f() default 1.5f;
}

@interface Hidden {
    String value();
}

@Target({ElementType.TYPE_USE, ElementType.TYPE_PARAMETER})
@Retention(RetentionPolicy.RUNTIME)
@interface Use {
    int value() default 0;
}

interface Shape {
    double area();

    default String describe() {
        return getClass().getSimpleName() + " with area " + area();
    }

    static Shape unit() {
        return () -> 1.0;
    }
}

enum Planet implements Shape {
    MERCURY(3.303e+23, 2.4397e6) {
        @Override
        public String toString() {
            return "closest";
        }
    },
    EARTH(5.976e+24, 6.37814e6);

    private final double mass;
    private final double radius;

    Planet(double mass, double radius) {
        this.mass = mass;
        this.radius = radius;
    }

    public double area() {
        return 4 * Math.PI * radius * radius;
    }

    double gravity() {
        return 6.67300E-11 * mass / (radius * radius);
    }
}

@Info(value = "main", numbers = {4, 5}, kind = ElementType.METHOD)
@Hidden("secret")
public class Main<@Use T extends Comparable<? super T>> implements Serializable, Comparator<String> {
    private static final long serialVersionUID = 42L;
    public static final int CONSTANT_INT = 123456;
    public static final String CONSTANT_STRING = "constant\u0000with nul and é€😀";
    public static final double CONSTANT_DOUBLE = Double.NaN;
    public static final float CONSTANT_FLOAT = -0.0f;
    public static final long CONSTANT_LONG = Long.MIN_VALUE;
    static final char CONSTANT_CHAR = '￿';

    private final List<@Use(1) T> items = new ArrayList<>();
    private int counter;
    @Deprecated
    protected volatile transient Map<String, List<? extends Number>> cache;

    class Inner {
        int read() {
            return counter++;
        }
    }

    static class Nested<K, V extends K> {
        final K key;
        final V value;

        Nested(K key, V value) {
            this.key = key;
            this.value = value;
        }
    }

    @Override
    public int compare(String a, String b) {
        return Integer.compare(a.length(), b.length());
    }

    public <X extends Exception> void mayThrow(boolean b, Supplier<X> s) throws X, IOException {
        if (b) {
            throw s.get();
        }
    }

    @SafeVarargs
    static <E> List<E> listOf(@Hidden("p") final E... elements) {
        List<E> l = new ArrayList<>();
        for (E e : elements) {
            l.add(e);
        }
        return l;
    }

    static int switchTable(int k) {
        switch (k) {
            case 0: return 10;
            case 1: return 11;
            case 2: return 12;
            case 3: return 13;
            case 4: return 14;
            case 5: return 15;
            default: return -1;
        }
    }

    static int switchLookup(int k) {
        switch (k) {
            case -1000: return 1;
            case 7: return 2;
            case 100000: return 3;
            default: return 0;
        }
    }

    static int switchString(String s) {
        switch (s) {
            case "alpha": return 1;
            case "beta": return 2;
            case "Aa": return 3;
            case "BB": return 4;
            default: return 0;
        }
    }

    static long arithmetic(long a, double b, float c, int d, short e, byte f, char g) {
        long r = a * d + (long) (b / c) - e % (f == 0 ? 1 : f) + g;
        r ^= r >>> 7;
        r |= (long) d << 3;
        int i = (int) r;
        i >>= 2;
        i <<= 1;
        double dd = -b + i;
        float ff = (float) dd * c;
        return r + (long) ff + (i & 0xff);
    }

    static int[][] matrix(int n) {
        int[][] m = new int[n][n + 1];
        String[][][] s = new String[2][3][];
        long[] ls = new long[n];
        for (int i = 0; i < n; i++) {
            for (int j = 0; j <= n; j++) {
                m[i][j] = i * j;
            }
            ls[i] = i;
        }
        outer:
        for (int i = 0; i < n; i++) {
            for (int j = 0; j < n; j++) {
                if (j > i) {
                    continue outer;
                }
                if (i * j > 20) {
                    break outer;
                }
            }
        }
        return s.length > 0 ? m : null;
    }

    static String tryCatch(String in) {
        StringBuilder sb = new StringBuilder();
        try (InputStream is = new ByteArrayInputStream(in.getBytes())) {
            int c;
            while ((c = is.read()) != -1) {
                sb.append((char) c);
            }
        } catch (IOException | RuntimeException e) {
            sb.append("error");
        } finally {
            sb.append('!');
        }
        Object lock = new Object();
        synchronized (lock) {
            sb.append('#');
        }
        try {
            Object o = in;
            Integer bad = (Integer) o;
            sb.append(bad);
        } catch (ClassCastException e) {
            sb.append("cce");
        }
        return sb.toString();
    }

    static String lambdas() {
        Function<Integer, Integer> twice = x -> x * 2;
        Supplier<List<String>> sup = ArrayList::new;
        List<String> l = sup.get();
        l.add("b");
        l.add("a");
        l.add("ccc");
        l.sort(Comparator.naturalOrder());
        int base = 10;
        Runnable r = () -> System.out.print("");
        r.run();
        Function<String, Integer> len = String::length;
        return twice.apply(base) + ":" + l + ":" + len.apply("four");
    }

    String innerClasses() {
        Inner in = new Inner();
        in.read();
        Object anon = new Object() {
            @Override
            public String toString() {
                return "anon" + counter;
            }
        };
        class Local {
            int v = in.read();
        }
        Nested<Number, Integer> n = new Nested<>(1, 2);
        return anon + "/" + new Local().v + "/" + n.key + n.value;
    }

    static Object typeAnnotations(Object o) {
        @Use(2) String s = (@Use(3) String) o;
        List<@Use(4) String> l = new ArrayList<@Use(5) String>();
        l.add(s);
        return l;
    }

    static int bigMethod(int x) {
        int y = x;
        y = y * 31 + 1; y = y * 31 + 2; y = y * 31 + 3; y = y * 31 + 4; y = y * 31 + 5;
        y = y * 31 + 6; y = y * 31 + 7; y = y * 31 + 8; y = y * 31 + 9; y = y * 31 + 10;
        if (y > 0) {
            y -= 1000;
        } else {
            y += 1000;
        }
        return y;
    }

    public static void main(String[] args) throws Exception {
        System.out.println(switchTable(3) + " " + switchTable(9) + " " + switchLookup(7) + " " + switchLookup(100000));
        System.out.println(switchString("beta") + " " + switchString("BB") + " " + switchString("zz"));
        System.out.println(arithmetic(123456789L, 2.5, 0.25f, 77, (short) -3, (byte) 5, 'q'));
        System.out.println(matrix(5)[4][5]);
        System.out.println(tryCatch("hello"));
        System.out.println(lambdas());
        System.out.println(new Main<String>().innerClasses());
        System.out.println(typeAnnotations("typed"));
        System.out.println(bigMethod(17));
        System.out.println(listOf(1, 2, 3));
        System.out.println(Planet.MERCURY + " " + Planet.EARTH.name() + " " + (Planet.EARTH.gravity() > 9));
        System.out.println(Shape.unit().area() + " " + CONSTANT_STRING.length() + " " + CONSTANT_CHAR);
        System.out.println(Main.class.getAnnotation(Info.class).value() + " " + Main.class.getAnnotation(Info.class).big());
        System.out.println(new Main<String>().compare("aa", "b"));
        try {
            new Main<String>().mayThrow(true, () -> new IllegalStateException("thrown"));
        } catch (IllegalStateException e) {
            System.out.println(e.getMessage());
        }
        Map<String, Integer> counts = new HashMap<>();
        for (String w : "a b a c b a".split(" ")) {
            counts.merge(w, 1, Integer::sum);
        }
        System.out.println(counts.get("a") + counts.get("b") * 10);
        assert args.length >= 0 : "never";
    }
}
