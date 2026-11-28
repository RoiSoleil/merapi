public class Sc {
    String s = "a";
    static String t = "z";
    Sc get() { return this; }
    public static void main(String[] args) {
        Sc c = new Sc();
        c.get().s += "b";
        c.s += 1;
        t += c.s;
        String[] arr = {"x"};
        arr[0] += "y";
        System.out.println(c.s + " " + t + " " + arr[0]);
    }
}
