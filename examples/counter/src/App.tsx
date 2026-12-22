import { NativeModules, Pressable, StyleSheet, Text, View } from 'ferrous-native';
import { useState } from 'react';

const { Primes } = NativeModules;

export function App() {
  const [count, setCount] = useState(0);
  const [answer, setAnswer] = useState<string>();

  async function findPrime() {
    setAnswer('Thinking…');
    try {
      setAnswer(`Prime number ${count} is ${await Primes.nth(count)}`);
    } catch (error) {
      setAnswer((error as Error).message);
    }
  }

  return (
    <View style={styles.screen}>
      <Text style={styles.title} accessibilityRole="header">
        Ferrous Native
      </Text>
      <View style={styles.card}>
        <Text style={styles.count} testID="count">
          {count}
        </Text>
        <Text style={styles.caption} testID="caption">
          {count} is{' '}
          <Text style={styles.strong}>{Primes.isPrime(count) ? 'prime' : 'not prime'}</Text>, says
          Rust
        </Text>
      </View>
      <View style={styles.row}>
        <View style={styles.half}>
          <Button label="−" name="Decrease" onPress={() => setCount((n) => Math.max(0, n - 1))} />
        </View>
        <View style={styles.half}>
          <Button label="+" name="Increase" onPress={() => setCount((n) => n + 1)} />
        </View>
      </View>
      <Button label={`Find prime number ${count}`} name="Find prime" onPress={findPrime} />
      <Text style={styles.caption} testID="answer">
        {answer ?? 'Runs on another thread'}
      </Text>
    </View>
  );
}

function Button(props: { label: string; name: string; onPress: () => void }) {
  return (
    <Pressable
      accessibilityLabel={props.name}
      accessibilityRole="button"
      onPress={props.onPress}
      style={({ pressed }) => [styles.button, pressed && styles.pressed]}
    >
      <Text style={styles.label}>{props.label}</Text>
    </Pressable>
  );
}

const styles = StyleSheet.create({
  screen: {
    flex: 1,
    justifyContent: 'center',
    padding: 24,
    gap: 16,
    backgroundColor: '#f4f1ee',
  },
  title: { fontSize: 20, fontWeight: 'bold', color: '#8a3b12', textAlign: 'center' },
  card: {
    alignItems: 'center',
    padding: 24,
    backgroundColor: 'white',
    borderRadius: 16,
    borderWidth: 1,
    borderColor: '#e3dcd5',
  },
  count: { fontSize: 72, fontWeight: 'bold', color: '#2b2320' },
  caption: { fontSize: 16, color: '#6b5f58', textAlign: 'center' },
  strong: { fontWeight: 'bold', color: '#2b2320' },
  row: { flexDirection: 'row', gap: 16 },
  half: { flex: 1 },
  button: {
    alignItems: 'center',
    paddingVertical: 14,
    paddingHorizontal: 20,
    backgroundColor: '#b7410e',
    borderRadius: 12,
  },
  pressed: { backgroundColor: '#8a3b12' },
  label: { fontSize: 18, fontWeight: 'bold', color: 'white' },
});
