public class Main {
    static String name() { return "Merapi"; }
    public static void main(String[] args) {
        String s = "Hello";
        s += ", ";
        s += name();
        s += '!';
        System.out.println(s);
        int n = 42;
        long l = 7L;
        double d = 2.5;
        float f = 0.5f;
        char c = 'z';
        boolean b = false;
        Object o = null;
        String nul = null;
        System.out.println("n=" + n + " l=" + l + " d=" + d + " f=" + f + " c=" + c + " b=" + b + " o=" + o + " s=" + nul);
        System.out.println(n + l + "x" + n + l);
        System.out.println('a' + 'b' + "c");
        System.out.println("c" + 'a' + 'b');
        System.out.println("" + null);
        String acc = "";
        for (int i = 0; i < 5; i++) {
            acc += i;
        }
        System.out.println(acc);
        System.out.println(s.length());
        System.out.println(s.charAt(1));
        System.out.println(s.substring(7));
        System.out.println(s.indexOf("M"));
        System.out.println(s.toUpperCase());
        System.out.println("a,b,c".replace(',', ';'));
        System.out.println(String.valueOf(3.0f));
        System.out.println("x".equals("x"));
        System.out.println("abc".compareTo("abd"));
        System.out.println(String.format("%d-%s", 5, "five"));
        StringBuilder sb = new StringBuilder();
        sb.append("a").append(1).append('c').append(2.0);
        System.out.println(sb.toString());
        System.out.println(sb.length());
        char[] chars = {'h', 'i'};
        System.out.println(new String(chars));
        System.out.println("\u0001\u0002" + n);
        System.out.println("x" + (1 + 2) + (3 + "y"));
        int[] arr = {1};
        arr[0] += 5;
        System.out.println("arr " + arr[0]);
    }
}
