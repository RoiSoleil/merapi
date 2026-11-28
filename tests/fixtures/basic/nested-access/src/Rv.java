public class Rv {
    private Long count = 0L;
    private int plain = 1;
    private String text = "t";
    private static double ratio = 1.5;
    private long big = 1;
    private char letter = 'a';

    class Inner {
        void bump() {
            count++;
            count += 2;
            ++count;
            plain *= 3;
            plain <<= 1;
            text += "!";
            ratio /= 2;
            plain++;
            other().plain += 5;
            big += 3;
            big >>= 1;
            letter += 1;
            other().count++;
        }
        Rv other() {
            System.out.println("other");
            return Rv.this;
        }
    }

    public static void main(String[] args) {
        Rv rv = new Rv();
        rv.new Inner().bump();
        System.out.println(rv.count + " " + rv.plain + " " + rv.text + " " + ratio + " " + rv.big + " " + rv.letter);
    }
}
