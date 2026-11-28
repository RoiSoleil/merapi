public class Main {
    static int a(int x) {
        int r = 0;
        for (int i = 0; i < 3; i++) {
            switch (x + i) {
                case 1:
                    return 9;
                case 2:
                    break;
                case 3:
                    continue;
                case 4:
                default:
                    r++;
            }
            r += 10;
        }
        return r;
    }
    static int b(Object o) {
        int r = 0;
        while (r < 5) {
            switch (o) {
                case Integer i when i > 3 -> { r += 2; continue; }
                case Integer i -> { break; }
                case String s -> r++;
                default -> { }
            }
            r += 3;
        }
        return r;
    }
    static int c(int x) {
        while (true) {
            try {
                if (x > 2) break;
                x++;
                continue;
            } catch (RuntimeException e) {
                break;
            } finally {
                x += 2;
            }
        }
        return x;
    }
    static String d(int x) {
        String s = switch (x) {
            case 1 -> { if (x > 0) yield "a"; else yield "b"; }
            case 2 -> { try { yield "c"; } finally { x++; } }
            default -> "d";
        };
        return s + x;
    }
    
    static int ta(int x) {
        int r = 0;
        for (int i = 0; i < 4; i++) {
            switch (x + i) {
                case 1: continue;
                case 2: break;
            }
            r++;
        }
        return r;
    }
    static int tb(int x) {
        int r = 0;
        while (r < 10) {
            r++;
            switch (x) {
                case 1:
                case 2: continue;
                default:
            }
            if (r > 3) break;
        }
        return r;
    }
    static int tc(int x) {
        int r = 0;
        outer:
        for (int i = 0; i < 3; i++) {
            switch (x) {
                case 1: break outer;
                case 2: { if (i > 0) continue outer; else break; }
                default: r += 2;
            }
            r++;
        }
        return r;
    }
    static int td(Object o) {
        int r = 0;
        for (int i = 0; i < 3; i++) {
            switch (o) {
                case Integer n when n > 1: continue;
                case Integer n: break;
                default: r++;
            }
            r += 10;
        }
        return r;
    }
    static int te(int x) {
        int r = 0;
        do {
            try {
                switch (x) {
                    case 1: continue;
                    default: r++;
                }
            } finally {
                r += 3;
            }
        } while (++x < 4);
        return r;
    }
    public static void main(String[] args) {
        for (int x = 0; x < 6; x++) System.out.print(a(x) + " " + c(x) + " " + d(x) + ";");
        System.out.println(b(1) + " " + b(5) + " " + b("s") + " " + b(1.0));
        for (int x = 0; x < 4; x++)
            System.out.print(ta(x) + "," + tb(x) + "," + tc(x) + "," + td(x) + "," + te(x) + ";");
        System.out.println();
    }
}
