import java.util.Date;

public class Main {
    @SuppressWarnings("deprecation")
    static int quiet(Date d) {
        return d.getMonth();
    }

    public static void main(String[] args) {
        Date d = new Date(120, 0, 15);
        System.out.println(d.getYear() + 1900);
        System.out.println(quiet(d));
        Integer boxed = new Integer(7);
        System.out.println(boxed + 1);
        Character c = new Character('x');
        System.out.println(c);
    }
}
