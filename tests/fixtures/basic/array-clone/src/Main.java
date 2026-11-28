import java.util.Arrays;
import java.util.function.Function;
import java.util.function.UnaryOperator;

public class Main {
    static int[] copy(int[] a) { return a.clone(); }
    static <T> T[] copyG(T[] a) { return a.clone(); }
    static <T extends Number> T[] copyB(T[] a) { return a.clone(); }

    int[][] grid = {{1, 2}, {3}};

    public static void main(String[] args) {
        int[] b = copy(new int[] {1, 2});
        String[] s = copyG(new String[] {"x", "y"});
        Integer[] n = copyB(new Integer[] {4, 5});
        System.out.println(b[1] + s[0] + n[1]);
        Main m = new Main();
        int[][] g = m.grid.clone();
        System.out.println((g != m.grid) + " " + (g[0] == m.grid[0]) + " " + g.length);
        System.out.println(m.grid[0].clone().length + args.clone().length);
        Object o = new long[] {7L}.clone();
        System.out.println(((long[]) o)[0]);
        UnaryOperator<String[]> u = String[]::clone;
        Function<char[], char[]> f = char[]::clone;
        System.out.println(Arrays.toString(u.apply(s)) + new String(f.apply("ab".toCharArray())));
        Function<double[], Object> h = x -> x.clone();
        System.out.println(((double[]) h.apply(new double[] {1.5}))[0]);
        Object[] objs = s.clone();
        System.out.println(objs.getClass().getSimpleName() + " " + s.clone().getClass().getSimpleName());
        System.out.println(Arrays.toString(Arrays.asList(1, 2).toArray().clone()));
    }
}
