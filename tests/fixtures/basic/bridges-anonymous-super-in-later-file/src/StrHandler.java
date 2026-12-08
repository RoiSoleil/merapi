class StrHandler extends Handler<String> {
    public void handle(String s) {
        System.out.println("base " + s);
    }
}

abstract class Handler<T> {
    public abstract void handle(T t);
}
