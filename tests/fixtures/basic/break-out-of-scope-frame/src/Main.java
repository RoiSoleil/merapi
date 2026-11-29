public class Main {
    int pos;
    int[] in;

    int scan() {
        int out = 0;
        main_loop:
        while (true) {
            int c;
            inner:
            while (true) {
                int ptr = pos;
                while (ptr < in.length) {
                    c = in[ptr++];
                    if (c != 0) {
                        pos = ptr;
                        break inner;
                    }
                    out++;
                }
                pos = ptr;
                return -1;
            }
            switch (c) {
                case 1:
                    c = 9;
                case 2:
                    out += 2;
                    c = 5;
                    break;
                case 3:
                    int count = 0;
                    int d;
                    do {
                        d = in[pos];
                        if (d != 3) {
                            break;
                        }
                        ++pos;
                        ++count;
                    } while (true);
                    boolean ok = d == 4 && count >= 1;
                    if (ok) {
                        ++pos;
                        break main_loop;
                    }
                    break;
            }
            out += c;
        }
        return out;
    }

    static int labeledContinue(int[][] rows) {
        int total = 0;
        outer:
        for (int[] row : rows) {
            int sum = 0;
            for (int v : row) {
                long wide = v * 2L;
                if (wide < 0) {
                    continue outer;
                }
                if (wide > 100) {
                    break outer;
                }
                sum += (int) wide;
            }
            double avg = row.length == 0 ? 0 : sum / (double) row.length;
            total += (int) avg;
        }
        String label = "t";
        return total + label.length();
    }

    static String block(int k) {
        String r = "none";
        found:
        {
            String tmp = "k" + k;
            if (k > 2) {
                r = tmp;
                break found;
            }
            long x = k * 3L;
            r = tmp + x;
        }
        int after = r.length();
        return r + after;
    }

    public static void main(String[] args) {
        Main m = new Main();
        m.in = new int[] {0, 1, 0, 2, 3, 3, 4, 0};
        System.out.println(m.scan());
        m.pos = 0;
        m.in = new int[] {0, 0};
        System.out.println(m.scan());
        System.out.println(labeledContinue(new int[][] {{1, 2}, {-1, 5}, {3}, {60, 1}, {7}}));
        System.out.println(block(1) + " " + block(5));
    }
}
