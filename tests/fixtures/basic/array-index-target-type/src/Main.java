public class Main {
    static int n = 1;
    static Integer boxed = 2;
    static int[] values = {10, 20, 30, 40};
    static int[][] rows = {{1, 2, 3}, {4, 5, 6}, {7, 8, 9}};

    static <T> T cast(Object o) {
        return (T) o;
    }

    public static void main(String[] args) {
        System.out.println(values[cast(boxed)]);
        System.out.println(values[n == 1 ? cast(boxed) : boxed]);
        System.out.println(rows[cast(n)][cast(boxed)]);
        System.out.println(new int[cast(boxed)].length);
        values[cast(boxed)] += 5;
        values[n == 0 ? 1 : cast(boxed)]++;
        System.out.println(values[switch (n) {
            case 0 -> 'a';
            case 1 -> cast(boxed);
            default -> boxed;
        }]);
        System.out.println(new int[switch (n) {
            case 0 -> (byte) 3;
            default -> boxed;
        }][n == 1 ? boxed : 7].length);
    }
}
