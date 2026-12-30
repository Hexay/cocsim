interface LoadingProps {
  text: string;
}

export function Loading({ text }: LoadingProps) {
  return (
    <div className="loading" role="status">
      <span aria-hidden="true" />
      <p>{text}</p>
    </div>
  );
}
