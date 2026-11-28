public class Main {
    static final String KEY = "key";

    static int lookup(String s) {
        switch (s) {
            case "alpha":
                return 1;
            case "beta":
            case "gamma":
                return 2;
            case KEY:
                return 3;
            case "Aa":
                return 4;
            case "BB":
                return 5;
            case "":
                return 6;
            default:
                return -1;
        }
    }

    static String fall(String s) {
        StringBuilder sb = new StringBuilder();
        switch (s) {
            case "a":
                sb.append("a");
            case "b":
                sb.append("b");
                break;
            case "c":
                sb.append("c");
        }
        return sb.toString();
    }

    static String arrows(String s) {
        switch (s) {
            case "x", "y" -> {
                return "xy";
            }
            case "z" -> System.out.println("zed");
            default -> {
            }
        }
        return "-";
    }

    static void empty(String s) {
        switch (s) {
        }
    }

    static int onlyDefault(String s) {
        switch (s) {
            default:
                return 42;
        }
    }

    static int inLoop(String[] words) {
        int n = 0;
        loop:
        for (String w : words) {
            switch (w) {
                case "stop":
                    break loop;
                case "skip":
                    continue;
                case "two":
                    n += 2;
                    break;
                default:
                    n++;
            }
        }
        return n;
    }

    public static void main(String[] args) {
        String[] inputs = {"alpha", "beta", "gamma", "key", "Aa", "BB", "", "delta"};
        for (String in : inputs) {
            System.out.println(in + " -> " + lookup(in));
        }
        System.out.println(fall("a") + fall("b") + fall("c") + fall("d"));
        System.out.println(arrows("x") + arrows("y") + arrows("z") + arrows("w"));
        empty("e");
        try {
            empty(null);
        } catch (NullPointerException e) {
            System.out.println("npe empty");
        }
        try {
            lookup(null);
        } catch (NullPointerException e) {
            System.out.println("npe lookup");
        }
        System.out.println(onlyDefault("q"));
        System.out.println(inLoop(new String[] {"a", "two", "skip", "b", "stop", "c"}));
    }
}
