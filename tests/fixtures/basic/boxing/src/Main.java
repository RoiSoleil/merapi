public class Main {
    static int unbox(Integer i) { return i + 1; }
    static Integer box(int i) { return i; }
    static long widen(Integer i) { return i; }
    public static void main(String[] args) {
        Integer a = 127, b = 127;
        System.out.println(a == b);
        Integer c = 1000, d = 1000;
        System.out.println(c.equals(d));
        System.out.println(c.intValue() == d);
        int sum = a + c;
        System.out.println(sum);
        System.out.println(unbox(5));
        System.out.println(box(6));
        System.out.println(widen(7));
        Integer counter = 0;
        counter++;
        counter += 5;
        System.out.println(counter);
        Long big = 5L;
        big *= 3;
        System.out.println(big);
        Double dd = 2.5;
        double prod = dd * 2;
        System.out.println(prod);
        Boolean t = true;
        if (t) System.out.println("true!");
        Character ch = 'x';
        char next = (char) (ch + 1);
        System.out.println(next);
        Object o = 42;
        System.out.println(o);
        int fromObject = (Integer) o;
        System.out.println(fromObject);
        int cast = (int) o;
        System.out.println(cast + 1);
        Byte by = 3;
        Short sh = 4;
        System.out.println(by + sh);
        Object list = 3.5;
        System.out.println(list instanceof Double);
        Integer n = null;
        System.out.println(n == null);
        long l = a;
        System.out.println(l);
        Integer[] arr = {1, 2, 3};
        int total = 0;
        for (int v : arr) total += v;
        System.out.println(total);
        System.out.println(true ? 1 : 'a');
        System.out.println(false ? 1 : 'a');
        System.out.println(true ? a : 2);
    }
}
