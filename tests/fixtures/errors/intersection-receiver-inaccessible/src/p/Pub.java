package p;

public class Pub extends Hid implements HidI {
    public static Pub a() { return new Pub(); }
    public static Sib b() { return new Sib(); }
    public static <T extends Hid & HidI> T gen() { return null; }
}
