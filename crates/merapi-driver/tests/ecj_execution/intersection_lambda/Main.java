import p.Marker;
import p.Visible;

public class Main {
    static int value(Visible v) {
        return ((Marker & Visible) v).value();
    }

    public static void main(String[] args) {
        System.out.println(value((Visible & Marker) () -> 3));
    }
}
