public class Main {
    public static void main(String[] args) {
        int n = 100;
        boolean[] composite = new boolean[n + 1];
        for (int i = 2; i * i <= n; i++) {
            if (!composite[i]) {
                for (int j = i * i; j <= n; j += i) composite[j] = true;
            }
        }
        StringBuilder sb = new StringBuilder();
        int count = 0;
        for (int i = 2; i <= n; i++) {
            if (!composite[i]) {
                sb.append(i).append(' ');
                count++;
            }
        }
        System.out.println(sb.toString().trim());
        System.out.println(count);
        int[][] m = new int[4][4];
        for (int i = 0; i < 4; i++)
            for (int j = 0; j < 4; j++)
                m[i][j] = i == j ? 1 : i + j;
        long trace = 0;
        for (int i = 0; i < m.length; i++) trace += m[i][i];
        System.out.println(trace);
        int[] bubble = {5, 2, 9, 1, 5, 6};
        for (int i = 0; i < bubble.length; i++) {
            for (int j = 0; j < bubble.length - 1 - i; j++) {
                if (bubble[j] > bubble[j + 1]) {
                    int t = bubble[j];
                    bubble[j] = bubble[j + 1];
                    bubble[j + 1] = t;
                }
            }
        }
        for (int v : bubble) System.out.print(v);
        System.out.println();
    }
}
