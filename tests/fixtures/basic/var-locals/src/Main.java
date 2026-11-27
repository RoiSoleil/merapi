public class Main {
    public static void main(String[] args) {
        var i = 10;
        var l = 5L;
        var s = "str";
        var arr = new int[] {1, 2};
        var sb = new StringBuilder("x");
        sb.append(i);
        for (var v : arr) i += v;
        for (var k = 0; k < 2; k++) l += k;
        System.out.println(i + " " + l + " " + s + " " + sb);
        final int f = 4;
        final String fs = "f" + f;
        System.out.println(fs);
        var c = 'c';
        c++;
        System.out.println(c);
        var d = 1.0 * i;
        System.out.println(d);
    }
}
