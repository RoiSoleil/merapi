class Node {
    int value;
    Node next;
    Node(int value, Node next) {
        this.value = value;
        this.next = next;
    }
}

class Stack {
    private Node top;
    private int size;
    void push(int v) {
        top = new Node(v, top);
        size++;
    }
    int pop() {
        int v = top.value;
        top = top.next;
        size--;
        return v;
    }
    boolean isEmpty() { return top == null; }
    int size() { return size; }
}

public class Main {
    public static void main(String[] args) {
        Stack s = new Stack();
        for (int i = 1; i <= 5; i++) s.push(i * i);
        System.out.println(s.size());
        String out = "";
        while (!s.isEmpty()) out += s.pop() + " ";
        System.out.println(out.trim());
    }
}
