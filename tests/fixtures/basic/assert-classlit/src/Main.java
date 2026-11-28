public class Main {
    static int checks;

    static int positive(int x) {
        assert x > 0 : "not positive: " + x;
        assert x != 13;
        assert true;
        checks++;
        return x;
    }

    static void details(int kind) {
        switch (kind) {
            case 0: assert false : 'c'; break;
            case 1: assert false : 42L; break;
            case 2: assert false : 1.5f; break;
            case 3: assert false : 2.5; break;
            case 4: assert false : true; break;
            case 5: assert false : (byte) 7; break;
            case 6: assert false : new Object() == null; break;
            default: assert false;
        }
    }

    public static void main(String[] args) {
        System.out.println(positive(5));
        boolean enabled = false;
        assert enabled = true;
        System.out.println("assertions " + enabled);
        try {
            positive(-1);
            System.out.println("no error");
        } catch (AssertionError e) {
            System.out.println("error " + e.getMessage());
        }
        for (int k = 0; k < 8; k++) {
            try {
                details(k);
                System.out.println("ok " + k);
            } catch (AssertionError e) {
                System.out.println("detail " + e.getMessage());
            }
        }
        System.out.println(int.class + " " + void.class + " " + String.class.getName());
        System.out.println(int[].class.getName() + " " + String[][].class.getName() + " " + java.util.List.class.getSimpleName());
        System.out.println(Main.class.desiredAssertionStatus() + " " + checks);
        Object c = long.class;
        System.out.println(c == Long.TYPE);
    }
}
