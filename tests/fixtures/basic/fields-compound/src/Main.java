public class Main {
    static long total;
    static int count;
    long inst;
    double avg;
    static String text = "";
    byte small;
    public static void main(String[] args) {
        total += 5;
        total++;
        long before = total++;
        long after = ++total;
        count += 3;
        int c2 = count--;
        System.out.println(total + " " + before + " " + after + " " + count + " " + c2);
        Main m = new Main();
        m.inst = 10;
        m.inst *= 4;
        long v = m.inst++;
        long w = --m.inst;
        System.out.println(m.inst + " " + v + " " + w);
        m.avg = 1.5;
        m.avg += m.inst;
        System.out.println(m.avg);
        text += "a";
        text += 1 + 2;
        System.out.println(text);
        m.small = 127;
        m.small++;
        System.out.println(m.small);
        int x = (count = 7) + 1;
        System.out.println(x + " " + count);
        long y = m.inst = 3;
        System.out.println(y);
        int[] arr = new int[3];
        int z = arr[1] = 9;
        System.out.println(z + arr[1]);
        double[] ds = {1.0};
        double old = ds[0]++;
        System.out.println(old + " " + ds[0]);
    }
}
