public class Main {
    private final int id;
    private final String label;
    private static final long START;
    private static final String MODE;

    static {
        long t = 5;
        START = t * 2;
        if (START > 3) {
            MODE = "big";
        } else {
            MODE = "small";
        }
    }

    Main(int id) {
        this(id, "item" + id);
    }

    Main(int id, String label) {
        this.id = id;
        if (label == null) {
            this.label = "none";
            return;
        }
        this.label = label;
    }

    static int classify(int n) {
        final int result;
        if (n < 0) {
            result = -1;
        } else if (n == 0) {
            result = 0;
        } else {
            result = 1;
        }
        return result;
    }

    static int viaSwitch(int n) {
        int r;
        switch (n) {
            case 1:
                r = 10;
                break;
            case 2:
                r = 20;
                break;
            default:
                r = 0;
        }
        return r;
    }

    static int viaLoop(int[] values) {
        int found;
        int i = 0;
        while (true) {
            if (values[i] > 2) {
                found = values[i];
                break;
            }
            i++;
        }
        return found;
    }

    static boolean viaConditions(boolean a, int v) {
        int x;
        if (a && (x = v) > 0) {
            return x > 1;
        }
        int y;
        if (!a || (y = v * 2) < 0) {
            return false;
        }
        return y > 5;
    }

    static String viaTry(String s) {
        String out;
        try {
            out = "num " + Integer.parseInt(s);
        } catch (NumberFormatException e) {
            out = "bad";
        }
        return out;
    }

    static int unusedUninitialized(boolean flag) {
        int never;
        int x = 3;
        if (flag) {
            never = 1;
            x += never;
        }
        return x;
    }

    public static void main(String[] args) {
        Main a = new Main(1);
        Main b = new Main(2, null);
        System.out.println(a.id + " " + a.label + " " + b.id + " " + b.label);
        System.out.println(START + " " + MODE);
        System.out.println(classify(-5) + " " + classify(0) + " " + classify(9));
        System.out.println(viaSwitch(1) + " " + viaSwitch(2) + " " + viaSwitch(3));
        System.out.println(viaLoop(new int[] {1, 2, 3, 4}));
        System.out.println(viaConditions(true, 2) + " " + viaConditions(false, 2) + " " + viaConditions(true, 0));
        System.out.println(viaTry("12") + " " + viaTry("x"));
        System.out.println(unusedUninitialized(true) + unusedUninitialized(false));
    }
}
