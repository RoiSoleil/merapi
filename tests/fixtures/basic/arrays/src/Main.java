public class Main {
    static int sum(int[] values) {
        int total = 0;
        for (int v : values) total += v;
        return total;
    }
    public static void main(String[] args) {
        int[] a = new int[5];
        for (int i = 0; i < a.length; i++) a[i] = i * i;
        System.out.println(sum(a));
        int[] b = {3, 1, 4, 1, 5, 9, 2, 6};
        int max = b[0];
        for (int v : b) if (v > max) max = v;
        System.out.println(max);
        String[] names = {"ada", "bob", "cy"};
        for (String n : names) System.out.print(n.length());
        System.out.println();
        int[][] grid = new int[3][4];
        grid[1][2] = 7;
        System.out.println(grid.length + " " + grid[0].length + " " + grid[1][2]);
        int[][] tri = {{1}, {1, 1}, {1, 2, 1}};
        for (int[] row : tri) {
            for (int v : row) System.out.print(v);
            System.out.print('|');
        }
        System.out.println();
        long[] ls = new long[2];
        ls[0] = 5;
        ls[0] += 10;
        ls[1]++;
        System.out.println(ls[0] + ls[1]);
        double[] ds = new double[] {1.5, 2.5};
        ds[1] *= 2;
        System.out.println(ds[0] + ds[1]);
        char[] cs = new char[3];
        cs[0] = 'x';
        cs[1] = (char) (cs[0] + 1);
        System.out.println(cs[1]);
        boolean[] flags = new boolean[2];
        flags[1] = !flags[0];
        System.out.println(flags[1]);
        byte[] bytes = {1, 2, 127};
        bytes[2]++;
        System.out.println(bytes[2]);
        int[][] jag = new int[2][];
        jag[0] = new int[] {9};
        System.out.println(jag[0][0]);
        Object[] objs = {"s", 1, 2.0};
        for (Object o : objs) System.out.print(o + ";");
        System.out.println();
        int idx = 0;
        int[] c = new int[3];
        c[idx++] = 10;
        c[idx++] = 20;
        System.out.println(c[0] + c[1] + c[2] + " " + idx);
        long[] counts = new long[1];
        long old = counts[0]++;
        System.out.println(old + " " + counts[0]);
        for (long v : new int[] {4, 5}) System.out.print(v * 2);
        System.out.println();
        System.out.println(java.util.Arrays.toString(b));
        java.util.Arrays.sort(b);
        System.out.println(java.util.Arrays.toString(b));
    }
}
