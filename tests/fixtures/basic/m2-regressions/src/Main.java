import java.io.IOException;

class Hidden {
    private int java;
    static Main nothing;
}

interface First {
    void run() throws IOException, InterruptedException;
}

interface Second {
    void run() throws java.io.FileNotFoundException;
}

interface Both extends First, Second {
}

public class Main extends Hidden {
    static String result = "";
    static Main shared;
    Main next;

    static String conditions(boolean t, boolean f) {
        boolean b1;
        boolean b2;
        String out = "";
        if (t ? (b1 = t) : false) {
            out += b1;
        }
        if (f ? true : (b2 = f)) {
            out += "?";
        } else {
            out += b2;
        }
        return out;
    }

    static String unreachableDeclaration(int n) {
        String r = "";
        switch (n) {
            case 20000:
                if (true) {
                    break;
                }
                int i = 1;
            default:
                i = 2;
                r += i;
        }
        return r;
    }

    static int selfReference() {
        int j = (j = 4) + 1;
        return j;
    }

    static void bothRun(Both b) {
        try {
            b.run();
        } catch (java.io.FileNotFoundException e) {
            System.out.println("fnf");
        }
    }

    public static void main(String[] args) {
        System.out.println(conditions(true, false) + " " + unreachableDeclaration(args.length) + " " + selfReference());
        System.out.println(java.lang.Long.toString(42));
        Main nul = null;
        nul.shared = new Main();
        System.out.println(shared != null);
        try {
            nothing.next.shared = null;
            System.out.println("no npe");
        } catch (NullPointerException e) {
            System.out.println("npe");
        }
    }
}
