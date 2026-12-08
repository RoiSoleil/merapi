public class B {
    static String m(int i, int j) {
        String r = "start";
        switch (i) {
            case 0:
                r = "a" + switch (j) {
                    case 1:
                        break;
                    default:
                        yield "x";
                };
                r = r + "!";
        }
        return r;
    }

    public static void main(String[] args) {
        System.out.println(m(0, 1) + " " + m(0, 2) + " " + m(1, 1));
    }
}
