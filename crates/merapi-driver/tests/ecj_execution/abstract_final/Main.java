public class Main {
    public static void main(String[] args) {
        try {
            Problem.call();
        } catch (ClassFormatError e) {
            System.out.println("wrong error");
        } catch (Error e) {
            System.out.println("compilation error");
        }
        System.out.println(Holder.E.A);
    }
}
